import { Link } from '@inertiajs/react';
import {
    ArrowRight,
    ArrowUpRight,
    Building2,
    ChevronRight,
    CircleCheck,
    CircleDashed,
    Grid2x2,
    KeyRound,
    MailOpen,
    Receipt,
    TimerReset,
    UserPlus,
    Users,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

import { ActivityList } from '@/components/console/activity';
import type { AuditEntry } from '@/components/console/activity';
import { ActivityChart } from '@/components/console/activity-chart';
import { AppTile } from '@/components/console/app-tile';
import { CopyButton } from '@/components/console/copy-button';
import { Person } from '@/components/console/person';
import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import type { ConsoleShell, Role } from '@/components/console/types';
import { roleLabels } from '@/components/console/types';
import type { GroupKey } from '@/components/landing/catalog';
import { groups } from '@/components/landing/catalog';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle } from '@/components/ui/empty';
import { Progress } from '@/components/ui/progress';
import ConsoleLayout from '@/layouts/ConsoleLayout';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    console: ConsoleShell;
    details: { publicId: string; createdAt: string };
    launcher: { code: string; area: string; group: GroupKey; url: string | null }[];
    activeApps: number;
    catalog: number;
    companies: number;
    branches: number;
    members: number;
    invited: number;
    employees: number;
    team: { name: string | null; email: string; role: Role; status: 'active' | 'invited' | 'suspended' }[];
    coverage: { group: GroupKey; active: number; total: number }[];
    /** The rest is absent for plain members, who may not read the audit trail or the billing. */
    activity: AuditEntry[] | null;
    trend: { until: string; at: string[] } | null;
    unpaidInvoices: number | null;
    expiring: { app: string; endsAt: string; state: 'ending' | 'grace' | 'lapsed' }[] | null;
}

const expiry = { ending: 'segera berakhir', grace: 'dalam masa tenggang', lapsed: 'berakhir, akses ditutup' };

export default function Overview({
    console,
    details,
    launcher,
    activeApps,
    catalog,
    companies,
    branches,
    members,
    invited,
    employees,
    team,
    coverage,
    activity,
    trend,
    unpaidInvoices,
    expiring,
}: Props) {
    const appName = useAppName();
    const tenant = console.tenant!;
    const root = `/t/${tenant.slug}`;
    const steps = [
        {
            done: companies > 0,
            label: 'Tambahkan perusahaan',
            note: 'Badan usaha yang dipakai semua aplikasi.',
            href: `${root}/companies`,
        },
        {
            done: activeApps > 0,
            label: 'Aktifkan aplikasi pertama',
            note: 'Pilih dari katalog; prasyaratnya ikut aktif.',
            href: `${root}/apps`,
        },
        {
            done: members + invited > 1,
            label: 'Undang rekan kerja',
            note: `Mereka masuk dengan akun ${appName} sendiri.`,
            href: `${root}/members`,
        },
    ];
    const done = steps.filter((step) => step.done).length;
    const attention: { icon: LucideIcon; title: string; note: string; href: string }[] = [
        ...(unpaidInvoices
            ? [
                  {
                      icon: Receipt,
                      title: `${unpaidInvoices} tagihan belum dibayar`,
                      note: 'Selesaikan di halaman Tagihan.',
                      href: `${root}/billing`,
                  },
              ]
            : []),
        ...(expiring ?? []).map((subscription) => ({
            icon: TimerReset,
            title: `${subscription.app} ${expiry[subscription.state]}`,
            note: `Berlaku sampai ${shortDate(subscription.endsAt)}.`,
            href: `${root}/billing`,
        })),
        ...(invited > 0
            ? [
                  {
                      icon: MailOpen,
                      title: `${invited} undangan belum diterima`,
                      note: 'Ingatkan penerimanya atau batalkan.',
                      href: `${root}/members`,
                  },
              ]
            : []),
    ];

    return (
        <ConsoleLayout
            title={tenant.name}
            subtitle={`Anda ${roleLabels[tenant.role].toLowerCase()} · dibuat ${shortDate(details.createdAt)}`}
            actions={
                console.canManage && (
                    <div className="flex flex-wrap gap-2">
                        <Button asChild variant="outline">
                            <Link href={`${root}/members`}>
                                <UserPlus /> Undang anggota
                            </Link>
                        </Button>
                        <Button asChild>
                            <Link href={`${root}/apps`}>
                                <Grid2x2 /> Kelola aplikasi
                            </Link>
                        </Button>
                    </div>
                )
            }
        >
            <Stats>
                <Stat
                    label="Aplikasi aktif"
                    value={activeApps}
                    hint={`dari ${catalog} di katalog`}
                    meter={(activeApps / catalog) * 100}
                    icon={Grid2x2}
                    href={`${root}/apps`}
                />
                <Stat
                    label="Perusahaan"
                    value={companies}
                    hint={branches === 0 ? 'Belum ada cabang' : `${branches} cabang`}
                    icon={Building2}
                    href={`${root}/companies`}
                />
                <Stat
                    label="Anggota aktif"
                    value={members}
                    hint={invited === 0 ? 'Tidak ada undangan tertunda' : `${invited} undangan menunggu`}
                    icon={Users}
                    href={`${root}/members`}
                />
                {unpaidInvoices !== null && (
                    <Stat
                        label="Tagihan belum dibayar"
                        value={unpaidInvoices}
                        hint={unpaidInvoices === 0 ? 'Tidak ada yang perlu dibayar' : 'Selesaikan di halaman Tagihan'}
                        icon={Receipt}
                        tone={unpaidInvoices === 0 ? 'default' : 'warning'}
                        href={`${root}/billing`}
                    />
                )}
            </Stats>

            {console.canManage && done < steps.length && (
                <Card className="mt-4">
                    <CardHeader>
                        <CardTitle>Langkah awal</CardTitle>
                        <CardDescription>
                            {done} dari {steps.length} selesai
                        </CardDescription>
                        <Progress
                            value={(done / steps.length) * 100}
                            aria-label="Langkah awal"
                            className="col-span-full mt-2"
                        />
                    </CardHeader>
                    <CardContent>
                        <ol className="grid gap-3 md:grid-cols-3">
                            {steps.map((step) => (
                                <li key={step.label}>
                                    <Link
                                        href={step.href}
                                        className="flex h-full gap-3 rounded-lg border p-4 text-sm transition hover:border-ring"
                                    >
                                        {step.done ? (
                                            <CircleCheck className="size-5 shrink-0 text-emerald-600 dark:text-emerald-500" />
                                        ) : (
                                            <CircleDashed className="size-5 shrink-0 text-muted-foreground" />
                                        )}
                                        <span>
                                            <span
                                                className={`block font-medium ${step.done ? 'text-muted-foreground line-through' : ''}`}
                                            >
                                                {step.label}
                                            </span>
                                            <span className="block text-muted-foreground">{step.note}</span>
                                        </span>
                                    </Link>
                                </li>
                            ))}
                        </ol>
                    </CardContent>
                </Card>
            )}

            {trend && (
                <>
                    {attention.length > 0 && (
                        <Card className="mt-4 gap-3">
                            <CardHeader>
                                <CardTitle>Perlu perhatian</CardTitle>
                                <CardDescription>{attention.length} hal menunggu Anda.</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <ul className="grid grid-cols-1 gap-2 @3xl/main:grid-cols-3">
                                    {attention.map((item) => (
                                        <li key={item.title}>
                                            <Link
                                                href={item.href}
                                                className="flex h-full items-center gap-3 rounded-lg border p-3 text-sm transition hover:border-ring"
                                            >
                                                <item.icon className="size-4 shrink-0 text-amber-600 dark:text-amber-500" />
                                                <span className="min-w-0 flex-1">
                                                    <span className="block font-medium">{item.title}</span>
                                                    <span className="block text-muted-foreground">{item.note}</span>
                                                </span>
                                                <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
                                            </Link>
                                        </li>
                                    ))}
                                </ul>
                            </CardContent>
                        </Card>
                    )}

                    <div className="mt-4">
                        <ActivityChart until={trend.until} at={trend.at} />
                    </div>
                </>
            )}

            <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-3">
                <Card className="lg:col-span-2">
                    <CardHeader>
                        <CardTitle>Aplikasi Anda</CardTitle>
                        <CardDescription>Dibuka dengan akun {appName}, tanpa mengetik password lagi.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        {launcher.length === 0 && activeApps > 0 ? (
                            <Empty className="border">
                                <EmptyHeader>
                                    <EmptyTitle>Belum ada aplikasi untuk Anda</EmptyTitle>
                                    <EmptyDescription>
                                        {console.canManage
                                            ? 'Beri diri Anda akses dari daftar anggota.'
                                            : 'Minta pemilik atau admin tenant memberi akses.'}
                                    </EmptyDescription>
                                </EmptyHeader>
                                {console.canManage && (
                                    <EmptyContent>
                                        <Button asChild>
                                            <Link href={`${root}/members`}>Atur akses</Link>
                                        </Button>
                                    </EmptyContent>
                                )}
                            </Empty>
                        ) : launcher.length === 0 ? (
                            <Empty className="border">
                                <EmptyHeader>
                                    <EmptyTitle>Belum ada aplikasi aktif</EmptyTitle>
                                    <EmptyDescription>Pilih aplikasi yang dibutuhkan dari katalog.</EmptyDescription>
                                </EmptyHeader>
                                <EmptyContent>
                                    <Button asChild>
                                        <Link href={`${root}/apps`}>Lihat katalog</Link>
                                    </Button>
                                </EmptyContent>
                            </Empty>
                        ) : (
                            <ul className="grid gap-3 sm:grid-cols-2">
                                {launcher.map((app) => {
                                    const body = (
                                        <>
                                            <AppTile code={app.code} />
                                            <span className="min-w-0 flex-1">
                                                <span className="block font-semibold">{app.code}</span>
                                                <span className="block text-sm text-muted-foreground">{app.area}</span>
                                                {app.url ? (
                                                    <StatusBadge tone="success" className="mt-2">
                                                        Buka <ArrowUpRight className="size-3" />
                                                    </StatusBadge>
                                                ) : (
                                                    <StatusBadge tone="neutral" className="mt-2">
                                                        Belum tersambung
                                                    </StatusBadge>
                                                )}
                                            </span>
                                        </>
                                    );

                                    return (
                                        <li key={app.code}>
                                            {app.url ? (
                                                <a
                                                    href={app.url}
                                                    className="flex h-full items-start gap-3 rounded-lg border p-3 transition hover:border-ring hover:shadow-md"
                                                >
                                                    {body}
                                                </a>
                                            ) : (
                                                <div className="flex h-full items-start gap-3 rounded-lg border border-dashed p-3">
                                                    {body}
                                                </div>
                                            )}
                                        </li>
                                    );
                                })}
                            </ul>
                        )}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>Cakupan ekosistem</CardTitle>
                        <CardDescription>Aplikasi aktif di tiap kelompok.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <ul className="grid gap-5">
                            {coverage.map((part) => {
                                const group = groups.find((candidate) => candidate.key === part.group)!;

                                return (
                                    <li key={part.group} className="grid gap-2 text-sm">
                                        <span className="flex justify-between gap-3">
                                            <span className="font-medium">{group.title}</span>
                                            <span className="text-muted-foreground tabular-nums">
                                                {part.active} / {part.total}
                                            </span>
                                        </span>
                                        <Progress
                                            value={(part.active / part.total) * 100}
                                            aria-label={group.title}
                                            className="h-1.5"
                                        />
                                        <span className="text-muted-foreground">{group.note}</span>
                                    </li>
                                );
                            })}
                        </ul>
                    </CardContent>
                </Card>
            </div>

            <div className="mt-4 grid grid-cols-1 items-start gap-4 lg:grid-cols-3">
                {activity && (
                    <Card className="lg:col-span-2">
                        <CardHeader>
                            <CardTitle>Aktivitas terbaru</CardTitle>
                            <CardDescription>Perubahan terakhir di tenant ini.</CardDescription>
                            <CardAction>
                                <Button asChild variant="ghost" size="sm">
                                    <Link href={`${root}/audit`}>
                                        Semua <ArrowRight />
                                    </Link>
                                </Button>
                            </CardAction>
                        </CardHeader>
                        <CardContent>
                            {activity.length === 0 ? (
                                <p className="text-sm text-muted-foreground">Belum ada perubahan tercatat.</p>
                            ) : (
                                <ActivityList entries={activity} withDate />
                            )}
                        </CardContent>
                    </Card>
                )}
                <div className={`grid grid-cols-1 gap-4 ${activity ? '' : 'lg:col-span-3 lg:grid-cols-2'}`}>
                    <Card>
                        <CardHeader>
                            <CardTitle>Tim</CardTitle>
                            <CardDescription>
                                {members + invited} orang terdaftar
                                {employees > 0 && ` · ${employees} karyawan`}
                            </CardDescription>
                            <CardAction>
                                <Button asChild variant="ghost" size="sm">
                                    <Link href={`${root}/members`}>
                                        Semua <ArrowRight />
                                    </Link>
                                </Button>
                            </CardAction>
                        </CardHeader>
                        <CardContent>
                            <ul className="grid grid-cols-1 gap-3">
                                {team.map((person) => (
                                    <li key={person.email} className="flex items-center gap-3 text-sm">
                                        <Person name={person.name ?? person.email} />
                                        <span className="min-w-0 flex-1">
                                            <span className="block truncate font-medium">
                                                {person.name ?? person.email}
                                            </span>
                                            <span className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-muted-foreground">
                                                {roleLabels[person.role]}
                                                {person.status !== 'active' && (
                                                    <StatusBadge
                                                        tone={person.status === 'invited' ? 'warning' : 'danger'}
                                                    >
                                                        {person.status === 'invited' ? 'Diundang' : 'Ditangguhkan'}
                                                    </StatusBadge>
                                                )}
                                            </span>
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <KeyRound className="size-4" /> Integrasi
                            </CardTitle>
                            <CardDescription>Aplikasi lain mengenali tenant ini lewat ID berikut.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <div className="flex items-center gap-2 rounded-lg border bg-muted px-3 py-2">
                                <code className="min-w-0 flex-1 truncate text-xs">{details.publicId}</code>
                                <CopyButton text={details.publicId} label="Salin ID tenant" />
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </div>
        </ConsoleLayout>
    );
}

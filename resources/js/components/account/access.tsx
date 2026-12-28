import { Link } from '@inertiajs/react';
import { ArrowUpRight, Building2, ChevronRight, Unplug } from 'lucide-react';

import type { ConnectedApplication, Organization, Workspace } from '@/components/account/types';
import { AppTile } from '@/components/console/app-tile';
import { Person } from '@/components/console/person';
import { shortDate } from '@/components/console/time';
import { roleLabels } from '@/components/console/types';
import { StatusBadge } from '@/components/status-badge';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import { useAppName } from '@/hooks/use-app-name';

export function Workspaces({ workspaces }: { workspaces: Workspace[] }) {
    const appName = useAppName();
    return (
        <Card>
            <CardHeader>
                <CardTitle>Aplikasi Anda</CardTitle>
                <CardDescription>Dibuka dengan akun {appName}, tanpa membuat akun baru.</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
                {workspaces.map((workspace) => (
                    <section key={workspace.name} className="grid gap-2">
                        <h3 className="text-sm font-medium">{workspace.name}</h3>
                        <ul className="divide-y rounded-lg border">
                            {workspace.apps.map((app) => (
                                <li key={app.code} className="flex items-center gap-3 p-4">
                                    <AppTile code={app.code} />
                                    <div className="min-w-0 flex-1">
                                        <p className="truncate text-sm font-medium">{app.code}</p>
                                        <p className="truncate text-sm text-muted-foreground">{app.area}</p>
                                    </div>
                                    {app.url && (
                                        <Button asChild size="sm">
                                            <a href={app.url}>
                                                Buka <ArrowUpRight />
                                            </a>
                                        </Button>
                                    )}
                                </li>
                            ))}
                        </ul>
                    </section>
                ))}
            </CardContent>
        </Card>
    );
}

export function Applications({ applications }: { applications: ConnectedApplication[] }) {
    const appName = useAppName();
    return (
        <Card>
            <CardHeader>
                <CardTitle>Aplikasi yang memakai akun ini</CardTitle>
                <CardDescription>
                    Aplikasi yang Anda masuki lewat {appName} dan masih punya akses. Mengganti password mencabut
                    semuanya.
                </CardDescription>
            </CardHeader>
            <CardContent>
                {applications.length === 0 ? (
                    <Empty className="border py-8">
                        <EmptyHeader>
                            <EmptyMedia variant="icon">
                                <Unplug />
                            </EmptyMedia>
                            <EmptyTitle>Belum ada aplikasi</EmptyTitle>
                            <EmptyDescription>
                                Aplikasi muncul di sini setelah Anda masuk ke sana dengan akun {appName}.
                            </EmptyDescription>
                        </EmptyHeader>
                    </Empty>
                ) : (
                    <ul className="divide-y rounded-lg border">
                        {applications.map((application) => (
                            <li key={application.name} className="flex items-center gap-3 p-4">
                                <AppTile code={application.code ?? ''} />
                                <div className="min-w-0 flex-1">
                                    <p className="truncate text-sm font-medium">{application.name}</p>
                                    <p className="text-sm text-muted-foreground">
                                        Akses diperbarui {shortDate(application.lastUsedAt)}
                                    </p>
                                </div>
                                {application.url && (
                                    <Button asChild variant="outline" size="sm">
                                        <a href={application.url}>
                                            Buka <ArrowUpRight />
                                        </a>
                                    </Button>
                                )}
                            </li>
                        ))}
                    </ul>
                )}
            </CardContent>
        </Card>
    );
}

export function Organizations({ organizations, verified }: { organizations: Organization[]; verified: boolean }) {
    return (
        <Card>
            <CardHeader>
                <CardTitle>Organisasi</CardTitle>
                <CardDescription>Tempat Anda menjadi anggota, dan peran Anda di sana.</CardDescription>
            </CardHeader>
            <CardContent>
                {organizations.length === 0 ? (
                    <Empty className="border py-8">
                        <EmptyHeader>
                            <EmptyMedia variant="icon">
                                <Building2 />
                            </EmptyMedia>
                            <EmptyTitle>Belum bergabung dengan organisasi</EmptyTitle>
                            <EmptyDescription>
                                {verified
                                    ? 'Buat organisasi baru atau terima undangan di console.'
                                    : 'Verifikasi email dulu untuk membuat atau bergabung dengan organisasi.'}
                            </EmptyDescription>
                        </EmptyHeader>
                        {verified && (
                            <EmptyContent>
                                <Button asChild size="sm">
                                    <Link href="/tenants">Buka console</Link>
                                </Button>
                            </EmptyContent>
                        )}
                    </Empty>
                ) : (
                    <ul className="divide-y overflow-hidden rounded-lg border">
                        {organizations.map((organization) => {
                            // An employee has no console to open.
                            const open = organization.role !== 'employee';
                            const row = (
                                <>
                                    <Person
                                        name={organization.name}
                                        className="size-10 rounded-lg *:rounded-lg after:rounded-lg"
                                    />
                                    <span className="min-w-0 flex-1">
                                        <span className="block truncate text-sm font-medium">{organization.name}</span>
                                        {open && (
                                            <span className="block truncate text-sm text-muted-foreground">
                                                /t/{organization.slug}
                                            </span>
                                        )}
                                    </span>
                                    {organization.status === 'suspended' && (
                                        <StatusBadge tone="danger">Ditangguhkan</StatusBadge>
                                    )}
                                    <Badge variant="secondary">{roleLabels[organization.role]}</Badge>
                                    {open && <ChevronRight className="size-4 shrink-0 text-muted-foreground" />}
                                </>
                            );

                            return (
                                <li key={organization.slug}>
                                    {open ? (
                                        <Link
                                            href={`/t/${organization.slug}`}
                                            className="flex items-center gap-3 p-4 transition-colors outline-none hover:bg-muted/60 focus-visible:bg-muted"
                                        >
                                            {row}
                                        </Link>
                                    ) : (
                                        <div className="flex items-center gap-3 p-4">{row}</div>
                                    )}
                                </li>
                            );
                        })}
                    </ul>
                )}
            </CardContent>
        </Card>
    );
}

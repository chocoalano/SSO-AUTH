import { Link } from '@inertiajs/react';
import { Network, Plug, Plus, TriangleAlert, Users } from 'lucide-react';
import { useState } from 'react';

import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import { StatusBadge } from '@/components/status-badge';
import { ClientSheet } from '@/components/superadmin/client-form';
import { Blank } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Row {
    id: number;
    clientId: string;
    name: string;
    appCode: string | null;
    public: boolean;
    disabled: boolean;
    listens: boolean;
    people: number;
    sessions: number;
    failed: number;
    createdAt: string;
}

interface Props {
    admin: Admin;
    clients: Row[];
    applications: { code: string; area: string }[];
}

export default function Clients({ admin, clients, applications }: Props) {
    const [adding, setAdding] = useState(false);
    const active = clients.filter((client) => !client.disabled);

    return (
        <SuperadminLayout
            title="Klien SSO"
            subtitle="Aplikasi yang masuk lewat SSO platform ini: daftar, rahasia, sesi, dan pemberitahuan akun."
            actions={
                <Button size="sm" onClick={() => setAdding(true)}>
                    <Plus /> Daftarkan klien
                </Button>
            }
        >
            <div className="grid gap-6">
                <Stats>
                    <Stat
                        label="Klien aktif"
                        value={active.length}
                        icon={Network}
                        hint={`${clients.length} terdaftar`}
                    />
                    <Stat
                        label="Orang tersambung"
                        value={clients.reduce((sum, client) => sum + client.people, 0)}
                        icon={Users}
                        hint="Memberi izin ke aplikasi"
                    />
                    <Stat
                        label="Sesi berjalan"
                        value={clients.reduce((sum, client) => sum + client.sessions, 0)}
                        icon={Plug}
                        hint="Token yang masih berlaku"
                    />
                    <Stat
                        label="Gagal terkirim (7 hari)"
                        value={clients.reduce((sum, client) => sum + client.failed, 0)}
                        icon={TriangleAlert}
                        tone={clients.some((client) => client.failed > 0) ? 'warning' : 'default'}
                        hint="Pemberitahuan akun yang tidak sampai"
                    />
                </Stats>

                {clients.length === 0 ? (
                    <Blank icon={Network} title="Belum ada klien terdaftar">
                        Daftarkan aplikasi pertama agar penggunanya bisa masuk lewat SSO.
                    </Blank>
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Aplikasi</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead className="hidden text-right sm:table-cell">Orang</TableHead>
                                        <TableHead className="hidden text-right md:table-cell">Sesi</TableHead>
                                        <TableHead className="hidden pr-4 text-right lg:table-cell">
                                            Terdaftar
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {clients.map((client) => (
                                        <TableRow key={client.id}>
                                            <TableCell className="pl-4">
                                                <Link href={`/superadmin/clients/${client.id}`} className="block">
                                                    <span className="flex flex-wrap items-center gap-2 font-medium">
                                                        {client.name}
                                                        {client.appCode && (
                                                            <Badge variant="secondary">{client.appCode}</Badge>
                                                        )}
                                                    </span>
                                                    <span className="block max-w-56 truncate font-mono text-xs text-muted-foreground">
                                                        {client.clientId}
                                                    </span>
                                                </Link>
                                            </TableCell>
                                            <TableCell>
                                                <div className="flex flex-wrap gap-1.5">
                                                    {client.disabled ? (
                                                        <StatusBadge tone="danger">Nonaktif</StatusBadge>
                                                    ) : (
                                                        <StatusBadge tone="success">Aktif</StatusBadge>
                                                    )}
                                                    <StatusBadge tone="neutral">
                                                        {client.public ? 'Publik' : 'Rahasia'}
                                                    </StatusBadge>
                                                    {client.failed > 0 && (
                                                        <StatusBadge tone="warning">
                                                            {client.failed} gagal kirim
                                                        </StatusBadge>
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell className="hidden text-right tabular-nums sm:table-cell">
                                                {client.people}
                                            </TableCell>
                                            <TableCell className="hidden text-right tabular-nums md:table-cell">
                                                {client.sessions}
                                            </TableCell>
                                            <TableCell className="hidden pr-4 text-right text-muted-foreground lg:table-cell">
                                                {shortDate(client.createdAt)}
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
            </div>

            <ClientSheet admin={admin} applications={applications} open={adding} onOpenChange={setAdding} />
        </SuperadminLayout>
    );
}

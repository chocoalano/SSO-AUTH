import { Link } from '@inertiajs/react';
import { Check, ClipboardCheck, Copy, PlayCircle, Undo2, XCircle } from 'lucide-react';
import { useState } from 'react';

import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';
import { Change } from '@/components/superadmin/change';
import { Blank, Fact, Facts, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

type Status = 'pending' | 'approved' | 'rejected' | 'cancelled' | 'expired' | 'used';
type Risk = 'low' | 'medium' | 'high';

interface Approval {
    id: number;
    tenant: { name: string; slug: string } | null;
    operation: string;
    label: string;
    ticket: string;
    reason: string;
    requester: string | null;
    approver: string | null;
    risk: Risk;
    status: Status;
    decisionNote: string | null;
    expiresAt: string;
    decidedAt: string | null;
    usedAt: string | null;
    createdAt: string;
}

interface Detail extends Approval {
    /** Exactly what the operation will be carried out with. */
    params: Record<string, string>;
    hash: string;
    run: { id: number; status: string; code: string | null; message: string | null; finishedAt: string | null } | null;
}

interface QueueProps {
    admin: Admin;
    approver: boolean;
    queue: Approval[];
    mine: Approval[];
}

interface ShowProps {
    admin: Admin;
    approval: Detail;
    can_decide: boolean;
    can_cancel: boolean;
    can_run: boolean;
}

const states: Record<Status, [Tone, string]> = {
    pending: ['warning', 'Menunggu persetujuan'],
    approved: ['warning', 'Disetujui'],
    rejected: ['danger', 'Ditolak'],
    cancelled: ['neutral', 'Dibatalkan'],
    expired: ['neutral', 'Kedaluwarsa'],
    used: ['success', 'Sudah dipakai'],
};

const risks: Record<Risk, [Tone, string]> = {
    low: ['neutral', 'Risiko rendah'],
    medium: ['warning', 'Risiko sedang'],
    high: ['danger', 'Risiko tinggi'],
};

export default function SupportOperationApprovals(props: QueueProps | ShowProps) {
    return 'approval' in props ? <One {...props} /> : <Queue {...props} />;
}

function Queue({ approver, queue, mine }: QueueProps) {
    return (
        <SuperadminLayout
            title="Persetujuan operasi"
            subtitle="Permintaan operasi yang menunggu orang kedua. Permintaan Anda sendiri tidak muncul di antrean; periksa parameter persisnya sebelum menyetujui."
        >
            <div className="grid gap-6">
                <Card>
                    <CardHeader>
                        <CardTitle>Menunggu keputusan Anda</CardTitle>
                        <CardDescription>
                            Persetujuan berlaku 4 jam sejak permintaan dibuat dan hanya untuk satu kali pakai.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        {!approver ? (
                            <Blank icon={ClipboardCheck} title="Antrean ini hanya untuk penyetuju">
                                Antrean ini hanya untuk penyetuju dukungan; permintaan Anda ada di bawah.
                            </Blank>
                        ) : queue.length === 0 ? (
                            <Blank icon={ClipboardCheck} title="Tidak ada yang menunggu">
                                Permintaan baru dari tim dukungan muncul di sini.
                            </Blank>
                        ) : (
                            <List rows={queue} who="requester" />
                        )}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>Permintaan saya</CardTitle>
                        <CardDescription>
                            Setelah disetujui, Anda sendiri yang menekan Jalankan di halaman permintaannya.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        {mine.length === 0 ? (
                            <Blank title="Belum ada permintaan">
                                Ajukan dari tab Dukungan di halaman tenant, untuk operasi yang butuh persetujuan.
                            </Blank>
                        ) : (
                            <List rows={mine} who="approver" />
                        )}
                    </CardContent>
                </Card>
            </div>
        </SuperadminLayout>
    );
}

function List({ rows, who }: { rows: Approval[]; who: 'requester' | 'approver' }) {
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Tenant</TableHead>
                    <TableHead>Operasi</TableHead>
                    <TableHead className="hidden sm:table-cell">Tiket</TableHead>
                    <TableHead className="hidden md:table-cell">
                        {who === 'requester' ? 'Pemohon' : 'Penyetuju'}
                    </TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead>Berlaku sampai</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {rows.map((row) => (
                    <TableRow key={row.id}>
                        <TableCell>
                            <Link
                                href={`/superadmin/support-operation-approvals/${row.id}`}
                                className="font-medium underline-offset-4 hover:underline"
                            >
                                {row.tenant?.name ?? 'Tenant'}
                            </Link>
                        </TableCell>
                        <TableCell>{row.label}</TableCell>
                        <TableCell className="hidden font-mono text-xs sm:table-cell">{row.ticket}</TableCell>
                        <TableCell className="hidden text-muted-foreground md:table-cell">
                            {(who === 'requester' ? row.requester : row.approver) ?? '—'}
                        </TableCell>
                        <TableCell>
                            <StatusBadge tone={states[row.status][0]}>{states[row.status][1]}</StatusBadge>
                        </TableCell>
                        <TableCell className="text-muted-foreground">{when(row.expiresAt)}</TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

function One({ admin, approval, can_decide: canDecide, can_cancel: canCancel, can_run: canRun }: ShowProps) {
    const [tone, label] = states[approval.status];

    return (
        <SuperadminLayout
            title={`${approval.label} di ${approval.tenant?.name ?? 'tenant'}`}
            subtitle={`Tiket ${approval.ticket}. Persetujuan berlaku sampai ${when(approval.expiresAt)} dan hanya untuk satu kali pakai.`}
            parent={{ label: 'Persetujuan operasi', href: '/superadmin/support-operation-approvals' }}
            actions={
                <div className="flex flex-wrap gap-2">
                    {canRun && (
                        <Change
                            admin={admin}
                            label="Jalankan"
                            icon={PlayCircle}
                            destructive={approval.risk === 'high'}
                            title="Jalankan operasi ini?"
                            description="Operasi dikirim ke aplikasi tenant sekarang juga dengan parameter persis seperti di halaman ini. Tidak diulang otomatis, dan persetujuan ini habis dipakai."
                            method="post"
                            url={`/superadmin/support-operation-approvals/${approval.id}/run`}
                        />
                    )}
                    {canCancel && (
                        <Change
                            admin={admin}
                            label="Batalkan"
                            icon={Undo2}
                            title="Batalkan permintaan ini?"
                            description="Permintaan ditarik dan tidak akan dijalankan."
                            method="delete"
                            url={`/superadmin/support-operation-approvals/${approval.id}`}
                        />
                    )}
                </div>
            }
        >
            <div className="grid gap-6">
                {approval.status === 'pending' && !canDecide && (
                    <Notice tone="info" title="Harus disetujui orang lain">
                        Permintaan ini menunggu penyetuju dukungan selain pemohon. Setelah disetujui, pemohon menekan
                        Jalankan.
                    </Notice>
                )}
                {approval.decisionNote && (
                    <Notice tone="warning" title="Alasan penolakan">
                        {approval.decisionNote}
                    </Notice>
                )}
                {approval.run && (
                    <Notice tone={approval.run.status === 'succeeded' ? 'success' : 'warning'} title="Hasil operasi">
                        {approval.run.message ?? approval.run.status}
                        {approval.run.code && <span className="ml-1 font-mono text-xs">({approval.run.code})</span>}
                    </Notice>
                )}

                <Card>
                    <CardContent>
                        <Facts className="lg:grid-cols-4">
                            <Fact label="Status">
                                <StatusBadge tone={tone}>{label}</StatusBadge>
                            </Fact>
                            <Fact label="Risiko">
                                <StatusBadge tone={risks[approval.risk][0]}>{risks[approval.risk][1]}</StatusBadge>
                            </Fact>
                            <Fact label="Pemohon">{approval.requester ?? '—'}</Fact>
                            <Fact label="Penyetuju">{approval.approver ?? '—'}</Fact>
                            <Fact label="Diajukan">{when(approval.createdAt)}</Fact>
                            <Fact label="Diputuskan">{when(approval.decidedAt)}</Fact>
                            <Fact label="Berlaku sampai">{when(approval.expiresAt)}</Fact>
                            <Fact label="Dipakai">{when(approval.usedAt)}</Fact>
                        </Facts>
                        <p className="mt-4 text-sm whitespace-pre-line text-muted-foreground">{approval.reason}</p>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>Parameter</CardTitle>
                        <CardDescription>
                            Persis seperti yang akan dijalankan. Persetujuan terikat pada hash di bawah ini.
                        </CardDescription>
                    </CardHeader>
                    <CardContent className="grid gap-3">
                        <Facts>
                            <Fact label="Operasi">
                                <span className="font-mono text-xs">{approval.operation}</span>
                            </Fact>
                            {Object.entries(approval.params).map(([name, value]) => (
                                <Fact key={name} label={name}>
                                    <span className="font-mono text-xs">{value}</span>
                                </Fact>
                            ))}
                        </Facts>
                        <Hash hash={approval.hash} />
                    </CardContent>
                </Card>

                {canDecide && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Keputusan</CardTitle>
                            <CardDescription>
                                Menyetujui berarti Anda sudah memeriksa parameter di atas. Bila parameternya berbeda
                                saat Anda mengklik, persetujuan ditolak dan Anda diminta membuka halaman ini lagi.
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="flex flex-wrap gap-2">
                            <Change
                                admin={admin}
                                label="Setujui"
                                icon={Check}
                                button={{ variant: 'default' }}
                                title="Setujui permintaan ini?"
                                description="Pemohon dapat menjalankan operasinya setelah ini. Alasan Anda tercatat bersama nama Anda."
                                method="post"
                                url={`/superadmin/support-operation-approvals/${approval.id}/decision`}
                                data={{ decision: 'approve', seen_hash: approval.hash }}
                            />
                            <Change
                                admin={admin}
                                label="Tolak"
                                icon={XCircle}
                                destructive
                                title="Tolak permintaan ini?"
                                description="Penolakan bersifat final. Tulis alasannya di bawah."
                                method="post"
                                url={`/superadmin/support-operation-approvals/${approval.id}/decision`}
                                data={{ decision: 'reject' }}
                            />
                        </CardContent>
                    </Card>
                )}
            </div>
        </SuperadminLayout>
    );
}

function Hash({ hash }: { hash: string }) {
    const [copied, setCopied] = useState(false);

    return (
        <div className="flex flex-wrap items-center gap-2 text-sm">
            <span className="text-muted-foreground">Hash</span>
            <span className="font-mono text-xs" title={hash}>
                {hash.slice(0, 16)}…
            </span>
            <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => {
                    void navigator.clipboard.writeText(hash).then(() => setCopied(true));
                }}
            >
                <Copy />
                {copied ? 'Tersalin' : 'Salin hash'}
            </Button>
        </div>
    );
}

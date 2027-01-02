import { Link } from '@inertiajs/react';
import { ClipboardCheck, EyeOff, Undo2, XCircle } from 'lucide-react';

import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';
import { Change } from '@/components/superadmin/change';
import { Blank, Fact, Facts, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import SuperadminLayout from '@/layouts/SuperadminLayout';

type Status =
    | 'proposed'
    | 'previewing'
    | 'previewed'
    | 'approved'
    | 'rejected'
    | 'executing'
    | 'executed'
    | 'failed'
    | 'expired'
    | 'cancelled';

type Kind = 'insert' | 'update' | 'delete';

interface ChangeRow {
    id: number;
    sessionId: number;
    tenant: { name: string; slug: string } | null;
    ticket: string;
    reason: string;
    proposer: string | null;
    approver: string | null;
    sql: string;
    kind: Kind;
    table: string;
    rows: number | null;
    hash: string | null;
    needsAdmin: boolean;
    status: Status;
    failure: string | null;
    decisionNote: string | null;
    expiresAt: string;
    decidedAt: string | null;
    executedAt: string | null;
    createdAt: string;
}

interface Preview {
    table: string;
    kind: Kind;
    rows: number;
    columns: string[];
    /** Columns of the table that are sensitive, which the write role cannot read and so are not here. */
    hidden: string[];
    before: (string | null)[][];
    after: (string | null)[][];
    needs_admin: boolean;
    hash: string;
}

interface QueueProps {
    admin: Admin;
    queue: ChangeRow[];
}

interface ShowProps {
    admin: Admin;
    change: ChangeRow;
    preview: Preview | null;
    can_decide: boolean;
    can_cancel: boolean;
}

const states: Record<Status, [Tone, string]> = {
    proposed: ['neutral', 'Diusulkan'],
    previewing: ['warning', 'Diuji coba'],
    previewed: ['warning', 'Menunggu persetujuan'],
    approved: ['warning', 'Disetujui'],
    rejected: ['danger', 'Ditolak'],
    executing: ['warning', 'Dijalankan'],
    executed: ['success', 'Selesai'],
    failed: ['danger', 'Gagal'],
    expired: ['neutral', 'Kedaluwarsa'],
    cancelled: ['neutral', 'Dibatalkan'],
};

const kinds: Record<Kind, string> = { insert: 'Tambah baris', update: 'Ubah baris', delete: 'Hapus baris' };

export default function SupportChanges(props: QueueProps | ShowProps) {
    return 'change' in props ? <One {...props} /> : <Queue {...props} />;
}

function Queue({ queue }: QueueProps) {
    return (
        <SuperadminLayout
            title="Antrean persetujuan"
            subtitle="Usul perubahan data tenant yang menunggu orang kedua. Usul Anda sendiri tidak muncul di sini."
        >
            {queue.length === 0 ? (
                <Blank icon={ClipboardCheck} title="Tidak ada yang menunggu">
                    Usul baru dari tim dukungan muncul di sini setelah diuji coba.
                </Blank>
            ) : (
                <Card className="py-0">
                    <CardContent className="px-0">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="pl-4">Tenant</TableHead>
                                    <TableHead>Tiket</TableHead>
                                    <TableHead className="hidden sm:table-cell">Perubahan</TableHead>
                                    <TableHead className="hidden md:table-cell">Pengusul</TableHead>
                                    <TableHead className="pr-4">Berlaku sampai</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {queue.map((change) => (
                                    <TableRow key={change.id}>
                                        <TableCell className="pl-4">
                                            <Link
                                                href={`/superadmin/support-changes/${change.id}`}
                                                className="font-medium underline-offset-4 hover:underline"
                                            >
                                                {change.tenant?.name ?? 'Tenant'}
                                            </Link>
                                        </TableCell>
                                        <TableCell className="font-mono text-xs">{change.ticket}</TableCell>
                                        <TableCell className="hidden sm:table-cell">
                                            {kinds[change.kind]} di <span className="font-mono">{change.table}</span>
                                            {change.rows !== null && `, ${change.rows} baris`}
                                            {change.needsAdmin && ' (perlu admin)'}
                                        </TableCell>
                                        <TableCell className="hidden text-muted-foreground md:table-cell">
                                            {change.proposer ?? '—'}
                                        </TableCell>
                                        <TableCell className="pr-4 text-muted-foreground">
                                            {when(change.expiresAt)}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            )}
        </SuperadminLayout>
    );
}

function One({ admin, change, preview, can_decide: canDecide, can_cancel: canCancel }: ShowProps) {
    const [tone, label] = states[change.status];

    return (
        <SuperadminLayout
            title={`Usul perubahan di ${change.tenant?.name ?? 'tenant'}`}
            subtitle={`Tiket ${change.ticket}`}
            parent={{ label: 'Akses dukungan', href: `/superadmin/support-sessions/${change.sessionId}` }}
            actions={
                <div className="flex flex-wrap gap-2">
                    {canCancel && (
                        <Change
                            admin={admin}
                            label="Batalkan usul"
                            icon={Undo2}
                            destructive
                            title="Batalkan usul ini?"
                            description="Usul ditarik dan tidak akan dijalankan."
                            method="delete"
                            url={`/superadmin/support-changes/${change.id}`}
                        />
                    )}
                </div>
            }
        >
            <div className="grid gap-6">
                <Card>
                    <CardContent>
                        <Facts className="lg:grid-cols-4">
                            <Fact label="Status">
                                <StatusBadge tone={tone}>{label}</StatusBadge>
                            </Fact>
                            <Fact label="Perubahan">
                                {kinds[change.kind]} di <span className="font-mono">{change.table}</span>
                            </Fact>
                            <Fact label="Jumlah baris">{change.rows ?? '—'}</Fact>
                            <Fact label="Berlaku sampai">{when(change.expiresAt)}</Fact>
                            <Fact label="Pengusul">{change.proposer ?? '—'}</Fact>
                            <Fact label="Penyetuju">{change.approver ?? '—'}</Fact>
                            <Fact label="Diputuskan">{when(change.decidedAt)}</Fact>
                            <Fact label="Dijalankan">{when(change.executedAt)}</Fact>
                        </Facts>
                        <p className="mt-4 text-sm whitespace-pre-line text-muted-foreground">{change.reason}</p>
                    </CardContent>
                </Card>

                {change.failure && (
                    <Notice tone="danger" title="Perubahan tidak dijalankan">
                        {change.failure}
                    </Notice>
                )}
                {change.decisionNote && (
                    <Notice tone="warning" title="Alasan penolakan">
                        {change.decisionNote}
                    </Notice>
                )}
                {change.needsAdmin && change.status === 'previewed' && (
                    <Notice tone="warning" title="Perlu admin dukungan">
                        Perubahan lebih dari 1.000 baris hanya bisa disetujui admin dukungan.
                    </Notice>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle>Pernyataan</CardTitle>
                        <CardDescription>Persis seperti yang diusulkan.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <pre className="max-h-48 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap">
                            {change.sql}
                        </pre>
                    </CardContent>
                </Card>

                <Previewed change={change} preview={preview} />

                {canDecide && change.status === 'previewed' && change.hash && (
                    <Card>
                        <CardHeader>
                            <CardTitle>Keputusan</CardTitle>
                            <CardDescription>
                                Persetujuan terikat pada pratinjau di atas. Bila hasilnya berbeda saat dijalankan,
                                perubahan dibatalkan tanpa mengubah apa pun.
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="flex flex-wrap gap-2">
                            <Change
                                admin={admin}
                                label="Setujui"
                                icon={ClipboardCheck}
                                button={{ variant: 'default' }}
                                title="Setujui perubahan ini?"
                                description="Perubahan dijalankan segera oleh proses latar belakang. Alasan Anda tercatat bersama nama Anda."
                                method="post"
                                url={`/superadmin/support-changes/${change.id}/decision`}
                                data={{ decision: 'approve', seen_hash: change.hash }}
                            />
                            <Change
                                admin={admin}
                                label="Tolak"
                                icon={XCircle}
                                destructive
                                title="Tolak perubahan ini?"
                                description="Penolakan bersifat final. Tulis alasannya di bawah."
                                method="post"
                                url={`/superadmin/support-changes/${change.id}/decision`}
                                data={{ decision: 'reject' }}
                            />
                        </CardContent>
                    </Card>
                )}
            </div>
        </SuperadminLayout>
    );
}

function Previewed({ change, preview }: { change: ChangeRow; preview: Preview | null }) {
    if (!preview) {
        return (
            <Notice tone="info" title="Pratinjau tidak tersedia">
                Pratinjau hanya disimpan 4 jam di cache dan hanya terbaca oleh pengusul dan penyetuju. Yang tercatat
                tetap jumlah baris ({change.rows ?? '—'}), tabel, dan hash pratinjau.
            </Notice>
        );
    }

    const shown = Math.max(preview.before.length, preview.after.length);

    return (
        <Card>
            <CardHeader>
                <CardTitle>Pratinjau</CardTitle>
                <CardDescription>
                    {preview.rows} baris. {shown < preview.rows ? `Hanya ${shown} baris pertama yang ditampilkan.` : ''}{' '}
                    Hash <span className="font-mono text-xs">{preview.hash.slice(0, 16)}</span>
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
                {preview.hidden.length > 0 && (
                    <Notice tone="info" title="Kolom sensitif tidak ditampilkan">
                        <span className="inline-flex items-center gap-1">
                            <EyeOff className="size-3.5" />
                            Role tulis tidak bisa membacanya, jadi tidak ada di pratinjau:
                        </span>{' '}
                        <span className="font-mono text-xs">{preview.hidden.join(', ')}</span>
                    </Notice>
                )}
                {preview.kind !== 'insert' && <Rows title="Sebelum" preview={preview} rows={preview.before} />}
                {preview.kind !== 'delete' && (
                    <Rows
                        title={preview.kind === 'insert' ? 'Baris baru' : 'Sesudah'}
                        preview={preview}
                        rows={preview.after}
                    />
                )}
            </CardContent>
        </Card>
    );
}

function Rows({ title, preview, rows }: { title: string; preview: Preview; rows: (string | null)[][] }) {
    return (
        <div className="grid gap-2">
            <h3 className="text-sm font-medium">{title}</h3>
            <div className="max-h-96 overflow-auto rounded-md border">
                <Table>
                    <TableHeader>
                        <TableRow>
                            {preview.columns.map((column) => (
                                <TableHead key={column} className="font-mono text-xs">
                                    {column}
                                </TableHead>
                            ))}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {rows.map((row, index) => (
                            <TableRow key={index}>
                                {row.map((cell, position) => (
                                    <TableCell key={position} className="font-mono text-xs">
                                        {cell ?? <span className="text-muted-foreground">NULL</span>}
                                    </TableCell>
                                ))}
                            </TableRow>
                        ))}
                    </TableBody>
                </Table>
            </div>
        </div>
    );
}

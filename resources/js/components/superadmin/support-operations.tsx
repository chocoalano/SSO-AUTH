import { PlayCircle, Send } from 'lucide-react';
import { Link } from '@inertiajs/react';
import { useState } from 'react';

import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';
import { ChangeDialog } from '@/components/superadmin/change';
import { Blank, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';

export interface OperationParam {
    name: string;
    label: string;
    kind: 'text' | 'choice';
    choices?: string[];
}

export interface OperationSpec {
    name: string;
    label: string;
    risk: 'low' | 'medium' | 'high';
    approval: boolean;
    params: OperationParam[];
}

export interface OperationRun {
    id: number;
    operation: string;
    label: string;
    operator: string | null;
    ticket: string;
    risk: 'low' | 'medium' | 'high';
    approved: boolean;
    status: 'issued' | 'succeeded' | 'refused' | 'failed' | 'unknown';
    httpStatus: number | null;
    code: string | null;
    message: string | null;
    createdAt: string;
}

export interface OperationApproval {
    id: number;
    label: string;
    ticket: string;
    requester: string | null;
    risk: 'low' | 'medium' | 'high';
    status: 'pending' | 'approved' | 'rejected' | 'cancelled' | 'expired' | 'used';
    expiresAt: string;
    createdAt: string;
}

const approvalStates: Record<OperationApproval['status'], [Tone, string]> = {
    pending: ['warning', 'Menunggu persetujuan'],
    approved: ['warning', 'Disetujui'],
    rejected: ['danger', 'Ditolak'],
    cancelled: ['neutral', 'Dibatalkan'],
    expired: ['neutral', 'Kedaluwarsa'],
    used: ['success', 'Sudah dipakai'],
};

const risks: Record<OperationSpec['risk'], [Tone, string]> = {
    low: ['neutral', 'Risiko rendah'],
    medium: ['warning', 'Risiko sedang'],
    high: ['danger', 'Risiko tinggi'],
};
const states: Record<OperationRun['status'], [Tone, string]> = {
    issued: ['warning', 'Menunggu jawaban'],
    succeeded: ['success', 'Berhasil'],
    refused: ['danger', 'Ditolak aplikasi'],
    failed: ['danger', 'Gagal'],
    unknown: ['warning', 'Hasil belum jelas'],
};

interface Props {
    admin: Admin;
    tenant: { slug: string; database: string | null; status: string };
    operations: OperationSpec[];
    runs: OperationRun[];
    approvals: OperationApproval[];
}

/** Orders a named operation in the tenant's application, and lists the last ones that were. */
export function SupportOperations({ admin, tenant, operations, runs, approvals }: Props) {
    const [name, setName] = useState(operations[0]?.name ?? '');
    const [ticket, setTicket] = useState('');
    const [params, setParams] = useState<Record<string, string>>({});
    const [open, setOpen] = useState(false);
    const chosen = operations.find((operation) => operation.name === name);
    const usable = tenant.status === 'active' && tenant.database !== null;
    const ready =
        usable &&
        chosen !== undefined &&
        ticket.trim() !== '' &&
        chosen.params.every((param) => (params[param.name] ?? '').trim() !== '');

    return (
        <Card>
            <CardHeader>
                <CardTitle>Operasi dukungan</CardTitle>
                <CardDescription>
                    Perintah bernama yang dijalankan aplikasi tenant sendiri, dengan aturan dan jejak auditnya. Perintah
                    hanya berlaku lima menit dan sekali pakai; hasilnya dicatat di platform dan di jejak audit tenant.
                    Operasi yang menambah hak akses butuh persetujuan orang kedua lebih dulu.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-5">
                {!usable && <Notice tone="warning">Database tenant ini belum siap atau tenant tidak aktif.</Notice>}
                <div className="grid gap-4 md:grid-cols-2">
                    <Field className="gap-2">
                        <FieldLabel htmlFor="operation">Operasi</FieldLabel>
                        <Select
                            value={name}
                            onValueChange={(value) => {
                                setName(value);
                                setParams({});
                            }}
                        >
                            <SelectTrigger id="operation" className="w-full">
                                <SelectValue placeholder="Pilih operasi" />
                            </SelectTrigger>
                            <SelectContent>
                                {operations.map((operation) => (
                                    <SelectItem key={operation.name} value={operation.name}>
                                        {operation.label}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        {chosen && (
                            <FieldDescription className="flex flex-wrap items-center gap-2">
                                <StatusBadge tone={risks[chosen.risk][0]}>{risks[chosen.risk][1]}</StatusBadge>
                                {chosen.approval && <Badge variant="outline">Butuh persetujuan orang kedua</Badge>}
                            </FieldDescription>
                        )}
                    </Field>
                    <Field className="gap-2">
                        <FieldLabel htmlFor="operation-ticket">Nomor tiket</FieldLabel>
                        <Input
                            id="operation-ticket"
                            value={ticket}
                            maxLength={120}
                            onChange={(event) => setTicket(event.target.value)}
                            placeholder="Misalnya TKT-1042"
                        />
                    </Field>
                    {chosen?.params.map((param) => (
                        <Field key={`${chosen.name}-${param.name}`} className="gap-2">
                            <FieldLabel htmlFor={`param-${param.name}`}>{param.label}</FieldLabel>
                            {param.kind === 'choice' ? (
                                <Select
                                    value={params[param.name] ?? ''}
                                    onValueChange={(value) => setParams({ ...params, [param.name]: value })}
                                >
                                    <SelectTrigger id={`param-${param.name}`} className="w-full">
                                        <SelectValue placeholder={`Pilih ${param.label.toLowerCase()}`} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {param.choices?.map((choice) => (
                                            <SelectItem key={choice} value={choice}>
                                                {choice}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            ) : (
                                <Input
                                    id={`param-${param.name}`}
                                    value={params[param.name] ?? ''}
                                    onChange={(event) => setParams({ ...params, [param.name]: event.target.value })}
                                />
                            )}
                        </Field>
                    ))}
                </div>
                <div>
                    <Button size="sm" disabled={!ready} onClick={() => setOpen(true)}>
                        {chosen?.approval ? <Send /> : <PlayCircle />}
                        {chosen?.approval ? 'Ajukan persetujuan' : 'Jalankan operasi'}
                    </Button>
                </div>
                {chosen && !chosen.approval && (
                    <ChangeDialog
                        admin={admin}
                        open={open}
                        onOpenChange={setOpen}
                        title={chosen.label}
                        description="Tulis alasannya (20 sampai 1.000 karakter). Perintah ditandatangani platform dan dikirim sekarang juga; tidak diulang otomatis."
                        action="Jalankan"
                        method="post"
                        url={`/superadmin/tenants/${tenant.slug}/support-operations`}
                        data={{ operation: chosen.name, ticket: ticket.trim(), params }}
                        ready={ready}
                        reasonLength={[20, 1000]}
                        destructive={chosen.risk === 'high'}
                    />
                )}
                {chosen?.approval && (
                    <ChangeDialog
                        admin={admin}
                        open={open}
                        onOpenChange={setOpen}
                        title={`Ajukan persetujuan: ${chosen.label}`}
                        description="Operasi ini baru berjalan setelah orang kedua dari tim dukungan menyetujui parameter persis yang Anda isi, lalu Anda sendiri menekan Jalankan di halaman permintaannya. Tulis alasannya (20 sampai 1.000 karakter)."
                        action="Ajukan"
                        method="post"
                        url={`/superadmin/tenants/${tenant.slug}/support-operation-approvals`}
                        data={{ operation: chosen.name, ticket: ticket.trim(), params }}
                        ready={ready}
                        reasonLength={[20, 1000]}
                    />
                )}
                <div>
                    <h3 className="mb-2 text-sm font-medium">Permintaan persetujuan tenant ini</h3>
                    {approvals.length === 0 ? (
                        <Blank title="Belum ada permintaan">
                            Belum ada permintaan persetujuan operasi untuk tenant ini.
                        </Blank>
                    ) : (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Waktu</TableHead>
                                    <TableHead>Pemohon</TableHead>
                                    <TableHead>Operasi</TableHead>
                                    <TableHead>Tiket</TableHead>
                                    <TableHead>Status</TableHead>
                                    <TableHead>Berlaku sampai</TableHead>
                                    <TableHead />
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {approvals.map((approval) => (
                                    <TableRow key={approval.id}>
                                        <TableCell>{when(approval.createdAt)}</TableCell>
                                        <TableCell>{approval.requester ?? '—'}</TableCell>
                                        <TableCell>{approval.label}</TableCell>
                                        <TableCell>{approval.ticket}</TableCell>
                                        <TableCell>
                                            <StatusBadge tone={approvalStates[approval.status][0]}>
                                                {approvalStates[approval.status][1]}
                                            </StatusBadge>
                                        </TableCell>
                                        <TableCell>{when(approval.expiresAt)}</TableCell>
                                        <TableCell>
                                            <Link
                                                href={`/superadmin/support-operation-approvals/${approval.id}`}
                                                className="font-medium underline-offset-4 hover:underline"
                                            >
                                                Buka
                                            </Link>
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    )}
                </div>
                <div>
                    <h3 className="mb-2 text-sm font-medium">Riwayat tenant ini</h3>
                    {runs.length === 0 ? (
                        <Blank title="Belum ada operasi">
                            Belum ada operasi dukungan yang dijalankan di tenant ini.
                        </Blank>
                    ) : (
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Waktu</TableHead>
                                    <TableHead>Operator</TableHead>
                                    <TableHead>Operasi</TableHead>
                                    <TableHead>Tiket</TableHead>
                                    <TableHead>Status</TableHead>
                                    <TableHead>Kode hasil</TableHead>
                                    <TableHead>Persetujuan</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {runs.map((run) => (
                                    <TableRow key={run.id}>
                                        <TableCell>{when(run.createdAt)}</TableCell>
                                        <TableCell>{run.operator ?? '—'}</TableCell>
                                        <TableCell>{run.label}</TableCell>
                                        <TableCell>{run.ticket}</TableCell>
                                        <TableCell>
                                            <StatusBadge tone={states[run.status][0]}>
                                                {states[run.status][1]}
                                            </StatusBadge>
                                        </TableCell>
                                        <TableCell>{run.code ?? '—'}</TableCell>
                                        <TableCell>{run.approved ? 'Ya' : 'Tidak'}</TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    )}
                </div>
            </CardContent>
        </Card>
    );
}

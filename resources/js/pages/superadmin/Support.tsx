import { Link, usePoll } from '@inertiajs/react';
import { ClipboardCheck, LifeBuoy, Pencil, Play, ShieldCheck, TerminalSquare, XCircle } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import type { Tone } from '@/components/status-badge';
import { Change, ChangeDialog, useChange } from '@/components/superadmin/change';
import { Blank, Fact, Facts, when } from '@/components/superadmin/parts';
import type { Admin } from '@/components/superadmin/types';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { InputOTP, InputOTPGroup, InputOTPSeparator, InputOTPSlot } from '@/components/ui/input-otp';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Spinner } from '@/components/ui/spinner';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Textarea } from '@/components/ui/textarea';
import SuperadminLayout from '@/layouts/SuperadminLayout';

type Mode = 'ro' | 'pii';

interface SessionRow {
    id: number;
    tenant: { name: string; slug: string } | null;
    ticket: string;
    reason: string;
    mode: Mode;
    sensitive: boolean;
    openedAt: string;
    expiresAt: string;
    closedAt: string | null;
    closedBy: 'operator' | 'expiry' | 'admin' | null;
    usable: boolean;
}

interface StatementRow {
    id: number;
    sql: string;
    status: 'queued' | 'running' | 'done' | 'error' | 'refused';
    refusal: string | null;
    rowCount: number | null;
    truncated: boolean;
    columns: string[] | null;
    durationMs: number | null;
    error: string | null;
    /** The database said a column is closed to this session. */
    unavailable: boolean;
    createdAt: string;
    finishedAt: string | null;
}

interface ChangeSummary {
    id: number;
    status:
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
    kind: 'insert' | 'update' | 'delete';
    table: string;
    rows: number | null;
    failure: string | null;
    createdAt: string;
}

interface Answer {
    columns: string[];
    rows: (string | null)[][];
    truncated: boolean;
}

interface IndexProps {
    admin: Admin;
    tenants: { name: string; slug: string }[];
    sessions: SessionRow[];
    selected: string | null;
    /** Whether the person may decide about others' changes, and so has a queue. */
    approver: boolean;
}

interface ShowProps {
    admin: Admin;
    session: SessionRow;
    statements: StatementRow[];
    changes: ChangeSummary[];
    approver: boolean;
}

const modes: Record<Mode, string> = { ro: 'Baca biasa', pii: 'Baca dengan data sensitif' };
const closings = { operator: 'Ditutup operator', expiry: 'Waktu habis', admin: 'Ditutup pengelola' };
const changeStates: Record<ChangeSummary['status'], [Tone, string]> = {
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
const changeKinds = { insert: 'Tambah baris', update: 'Ubah baris', delete: 'Hapus baris' };
const states: Record<StatementRow['status'], [Tone, string]> = {
    queued: ['neutral', 'Antre'],
    running: ['warning', 'Berjalan'],
    done: ['success', 'Selesai'],
    error: ['danger', 'Galat'],
    refused: ['danger', 'Ditolak'],
};

export default function Support(props: IndexProps | ShowProps) {
    return 'session' in props ? <Console {...props} /> : <Sessions {...props} />;
}

function Sessions({ admin, tenants, sessions, selected, approver }: IndexProps) {
    const [opening, setOpening] = useState(selected !== null);

    return (
        <SuperadminLayout
            title="Akses dukungan"
            subtitle="Membaca database tenant untuk keperluan dukungan, dan mengusulkan perubahan yang disetujui orang kedua. Setiap sesi dan setiap pernyataan tercatat dan tidak bisa diubah."
            actions={
                <div className="flex flex-wrap gap-2">
                    {approver && (
                        <Button size="sm" variant="outline" asChild>
                            <Link href="/superadmin/support-changes">
                                <ClipboardCheck />
                                Antrean persetujuan
                            </Link>
                        </Button>
                    )}
                    <Button size="sm" variant="outline" asChild>
                        <Link href="/superadmin/support-operation-approvals">
                            <ClipboardCheck />
                            Persetujuan operasi
                        </Link>
                    </Button>
                    <Button size="sm" onClick={() => setOpening(true)} disabled={tenants.length === 0}>
                        <LifeBuoy />
                        Buka sesi baru
                    </Button>
                </div>
            }
        >
            <div className="grid gap-6">
                <Notice tone="info" title="Cara kerjanya">
                    Sesi berlaku 60 menit dan hanya bisa membaca; perubahan data diusulkan dari halaman sesi dan baru
                    dijalankan setelah orang kedua menyetujui pratinjaunya. Kolom sensitif hanya terbuka di sesi dengan
                    alasan tambahan, dan pembukaannya dicatat juga di database tenant. Hasil bacaan hanya disimpan 10
                    menit dan hanya bisa dilihat oleh Anda.
                </Notice>

                {sessions.length === 0 ? (
                    <Blank icon={TerminalSquare} title="Belum ada sesi">
                        Buka sesi baru dengan nomor tiket dan alasan.
                    </Blank>
                ) : (
                    <Card className="py-0">
                        <CardContent className="px-0">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead className="pl-4">Tenant</TableHead>
                                        <TableHead>Tiket</TableHead>
                                        <TableHead className="hidden sm:table-cell">Mode</TableHead>
                                        <TableHead className="hidden md:table-cell">Berakhir</TableHead>
                                        <TableHead className="pr-4">Status</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {sessions.map((session) => (
                                        <TableRow key={session.id}>
                                            <TableCell className="pl-4">
                                                <Link
                                                    href={`/superadmin/support-sessions/${session.id}`}
                                                    className="font-medium underline-offset-4 hover:underline"
                                                >
                                                    {session.tenant?.name ?? 'Tenant'}
                                                </Link>
                                            </TableCell>
                                            <TableCell className="font-mono text-xs">{session.ticket}</TableCell>
                                            <TableCell className="hidden sm:table-cell">
                                                {modes[session.mode]}
                                            </TableCell>
                                            <TableCell className="hidden text-muted-foreground md:table-cell">
                                                {when(session.expiresAt)}
                                            </TableCell>
                                            <TableCell className="pr-4">
                                                <SessionState session={session} />
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}
            </div>

            <OpenSession admin={admin} tenants={tenants} selected={selected} open={opening} onOpenChange={setOpening} />
        </SuperadminLayout>
    );
}

function SessionState({ session }: { session: SessionRow }) {
    if (session.usable) {
        return <StatusBadge tone="success">Terbuka</StatusBadge>;
    }

    return <StatusBadge tone="neutral">{session.closedBy ? closings[session.closedBy] : 'Berakhir'}</StatusBadge>;
}

function OpenSession({
    admin,
    tenants,
    selected,
    open,
    onOpenChange,
}: {
    admin: Admin;
    tenants: IndexProps['tenants'];
    selected: string | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const [tenant, setTenant] = useState(selected ?? tenants[0]?.slug ?? '');
    const [ticket, setTicket] = useState('');
    const [mode, setMode] = useState<Mode>('ro');
    const [extra, setExtra] = useState('');
    const ready = tenant !== '' && ticket.trim() !== '' && (mode === 'ro' || extra.trim().length >= 20);

    return (
        <ChangeDialog
            admin={admin}
            open={open}
            onOpenChange={onOpenChange}
            title="Buka sesi dukungan"
            description="Sesi ini hanya membaca dan berlaku 60 menit. Tulis tiketnya dan alasan di bawah."
            action="Buka sesi"
            method="post"
            url={`/superadmin/tenants/${tenant}/support-sessions`}
            data={{ ticket: ticket.trim(), mode, ...(mode === 'pii' ? { pii_reason: extra.trim() } : {}) }}
            ready={ready}
        >
            <Field className="gap-2">
                <FieldLabel htmlFor="support-tenant">Tenant</FieldLabel>
                <Select value={tenant} onValueChange={setTenant}>
                    <SelectTrigger id="support-tenant" className="w-full">
                        <SelectValue placeholder="Pilih tenant" />
                    </SelectTrigger>
                    <SelectContent>
                        {tenants.map((item) => (
                            <SelectItem key={item.slug} value={item.slug}>
                                {item.name}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </Field>
            <Field className="gap-2">
                <FieldLabel htmlFor="support-ticket">Nomor tiket</FieldLabel>
                <Input
                    id="support-ticket"
                    value={ticket}
                    maxLength={120}
                    onChange={(event) => setTicket(event.target.value)}
                    placeholder="Misalnya TKT-1042"
                />
            </Field>
            <Field className="gap-2">
                <FieldLabel htmlFor="support-mode">Mode</FieldLabel>
                <Select value={mode} onValueChange={(value) => setMode(value as Mode)}>
                    <SelectTrigger id="support-mode" className="w-full">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="ro">{modes.ro}</SelectItem>
                        <SelectItem value="pii">{modes.pii}</SelectItem>
                    </SelectContent>
                </Select>
                <FieldDescription>
                    {mode === 'ro'
                        ? 'Kolom sensitif seperti gaji, identitas, dan rekening tidak tersedia.'
                        : 'Membuka kolom sensitif. Setiap pernyataan dicatat di database tenant.'}
                </FieldDescription>
            </Field>
            {mode === 'pii' && (
                <Field className="gap-2">
                    <FieldLabel htmlFor="support-extra">Alasan membuka data sensitif</FieldLabel>
                    <Textarea
                        id="support-extra"
                        rows={3}
                        value={extra}
                        onChange={(event) => setExtra(event.target.value)}
                        placeholder="Mengapa data sensitif perlu dibaca?"
                    />
                    <FieldDescription>Paling sedikit 20 karakter.</FieldDescription>
                </Field>
            )}
        </ChangeDialog>
    );
}

function Console({ admin, session, statements, changes }: ShowProps) {
    const busy = statements.some((statement) => statement.status === 'queued' || statement.status === 'running');
    const { start, stop } = usePoll(2000, { only: ['statements'] }, { autoStart: false });
    const [answers, setAnswers] = useState<Record<number, Answer | 'gone'>>({});

    useEffect(() => {
        if (busy) {
            start();
        }

        return stop;
    }, [busy, start, stop]);

    const latestDone = statements.find((statement) => statement.status === 'done');
    useEffect(() => {
        if (latestDone && answers[latestDone.id] === undefined) {
            void load(latestDone.id);
        }
        // Only a statement that has just finished is fetched on its own; the others on request.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [latestDone?.id]);

    async function load(id: number) {
        const response = await fetch(`/superadmin/support-statements/${id}`, {
            headers: { Accept: 'application/json' },
        });
        const body = response.ok ? ((await response.json()) as { result: Answer | null }) : null;
        setAnswers((known) => ({ ...known, [id]: body?.result ?? 'gone' }));
    }

    return (
        <SuperadminLayout
            title={session.tenant?.name ?? 'Sesi dukungan'}
            subtitle={`Tiket ${session.ticket}`}
            parent={{ label: 'Akses dukungan', href: '/superadmin/support-sessions' }}
            actions={
                session.usable && (
                    <Change
                        admin={admin}
                        label="Tutup sesi"
                        icon={XCircle}
                        destructive
                        title="Tutup sesi ini?"
                        description="Hasil bacaan yang tersimpan sementara dibuang, dan penutupannya dicatat di database tenant."
                        method="delete"
                        url={`/superadmin/support-sessions/${session.id}`}
                    />
                )
            }
        >
            <div className="grid gap-6">
                <Card>
                    <CardContent>
                        <Facts className="lg:grid-cols-4">
                            <Fact label="Tenant">{session.tenant?.name ?? '—'}</Fact>
                            <Fact label="Mode">{modes[session.mode]}</Fact>
                            <Fact label="Berakhir">{when(session.expiresAt)}</Fact>
                            <Fact label="Status">
                                <SessionState session={session} />
                            </Fact>
                        </Facts>
                        <p className="mt-4 text-sm whitespace-pre-line text-muted-foreground">{session.reason}</p>
                    </CardContent>
                </Card>

                {!session.sensitive && (
                    <Notice tone="info">
                        Kolom sensitif tidak tersedia di sesi ini. Pernyataan yang memintanya ditolak oleh database;
                        buka sesi dengan data sensitif bila memang perlu.
                    </Notice>
                )}
                {!session.usable && (
                    <Notice tone="warning" title="Sesi sudah berakhir">
                        Pernyataan baru ditolak. Riwayat di bawah tetap ada, tetapi hasil bacaannya sudah dibuang.
                    </Notice>
                )}

                {session.usable && <Ask admin={admin} session={session} />}
                {session.usable && <Propose admin={admin} session={session} />}

                {changes.length > 0 && (
                    <Card className="py-0">
                        <CardHeader className="pt-4">
                            <CardTitle>Usul perubahan di sesi ini</CardTitle>
                        </CardHeader>
                        <CardContent className="px-0">
                            <Table>
                                <TableBody>
                                    {changes.map((change) => {
                                        const [tone, label] = changeStates[change.status];

                                        return (
                                            <TableRow key={change.id}>
                                                <TableCell className="pl-4">
                                                    <Link
                                                        href={`/superadmin/support-changes/${change.id}`}
                                                        className="font-medium underline-offset-4 hover:underline"
                                                    >
                                                        {changeKinds[change.kind]} di{' '}
                                                        <span className="font-mono">{change.table}</span>
                                                        {change.rows !== null && `, ${change.rows} baris`}
                                                    </Link>
                                                </TableCell>
                                                <TableCell className="text-muted-foreground">
                                                    {when(change.createdAt)}
                                                </TableCell>
                                                <TableCell className="pr-4">
                                                    <StatusBadge tone={tone}>{label}</StatusBadge>
                                                </TableCell>
                                            </TableRow>
                                        );
                                    })}
                                </TableBody>
                            </Table>
                        </CardContent>
                    </Card>
                )}

                <div className="grid gap-4">
                    {statements.length === 0 && (
                        <Blank icon={TerminalSquare} title="Belum ada pernyataan">
                            Tulis SELECT di atas. Hanya satu pernyataan baca yang diterima sekali jalan.
                        </Blank>
                    )}
                    {statements.map((statement) => (
                        <StatementCard
                            key={statement.id}
                            statement={statement}
                            answer={answers[statement.id]}
                            onShow={() => void load(statement.id)}
                            readable={session.usable}
                        />
                    ))}
                </div>
            </div>
        </SuperadminLayout>
    );
}

function Ask({ admin, session }: { admin: Admin; session: SessionRow }) {
    const { send, processing, errors } = useChange();
    const [sql, setSql] = useState('');
    const [code, setCode] = useState('');
    const needsCode = !admin.confirmed;
    const other = Object.entries(errors).filter(([key]) => !['sql', 'code'].includes(key));

    return (
        <Card>
            <CardHeader>
                <CardTitle>Pernyataan</CardTitle>
                <CardDescription>
                    Satu pernyataan SELECT, WITH ... SELECT, atau EXPLAIN. Paling banyak 1.000 baris, 15 detik.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    noValidate
                    className="grid gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        send(
                            'post',
                            `/superadmin/support-sessions/${session.id}/statements`,
                            { sql, ...(code ? { code } : {}) },
                            () => setSql(''),
                        );
                    }}
                >
                    {other.map(([key, message]) => (
                        <Notice key={key} tone="danger">
                            {message}
                        </Notice>
                    ))}
                    <Field data-invalid={errors.sql ? true : undefined} className="gap-2">
                        <FieldLabel htmlFor="support-sql">SQL</FieldLabel>
                        <Textarea
                            id="support-sql"
                            rows={6}
                            className="font-mono text-sm"
                            value={sql}
                            onChange={(event) => setSql(event.target.value)}
                            aria-invalid={errors.sql ? true : undefined}
                            placeholder="SELECT id, full_name FROM hrms.employees ORDER BY id LIMIT 20"
                            spellCheck={false}
                        />
                        {errors.sql && <FieldError>{errors.sql}</FieldError>}
                    </Field>
                    {needsCode && (
                        <Field data-invalid={errors.code ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="support-code">Kode authenticator</FieldLabel>
                            <InputOTP id="support-code" maxLength={6} value={code} onChange={setCode}>
                                <InputOTPGroup>
                                    <InputOTPSlot index={0} />
                                    <InputOTPSlot index={1} />
                                    <InputOTPSlot index={2} />
                                </InputOTPGroup>
                                <InputOTPSeparator />
                                <InputOTPGroup>
                                    <InputOTPSlot index={3} />
                                    <InputOTPSlot index={4} />
                                    <InputOTPSlot index={5} />
                                </InputOTPGroup>
                            </InputOTP>
                            <FieldDescription>Sekali dalam 15 menit.</FieldDescription>
                            {errors.code && <FieldError>{errors.code}</FieldError>}
                        </Field>
                    )}
                    <div>
                        <Button
                            type="submit"
                            disabled={processing || sql.trim() === '' || (needsCode && code.length !== 6)}
                        >
                            {processing ? <Spinner /> : <Play />}
                            Jalankan
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>
    );
}

function Propose({ admin, session }: { admin: Admin; session: SessionRow }) {
    const { send, processing, errors } = useChange();
    const [sql, setSql] = useState('');
    const [code, setCode] = useState('');
    const needsCode = !admin.confirmed;
    const other = Object.entries(errors).filter(([key]) => !['sql', 'code'].includes(key));

    return (
        <Card>
            <CardHeader>
                <CardTitle>Usulkan perubahan data</CardTitle>
                <CardDescription>
                    Satu INSERT ... VALUES, UPDATE ... WHERE, atau DELETE ... WHERE pada satu tabel yang diizinkan. Usul
                    diuji coba dulu tanpa mengubah apa pun, lalu menunggu persetujuan orang lain. Fungsi waktu seperti
                    now() tidak dipakai; tulis tanggal dan jamnya langsung.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form
                    noValidate
                    className="grid gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        send('post', `/superadmin/support-sessions/${session.id}/changes`, {
                            sql,
                            ...(code ? { code } : {}),
                        });
                    }}
                >
                    {other.map(([key, message]) => (
                        <Notice key={key} tone="danger">
                            {message}
                        </Notice>
                    ))}
                    <Field data-invalid={errors.sql ? true : undefined} className="gap-2">
                        <FieldLabel htmlFor="support-change-sql">Pernyataan perubahan</FieldLabel>
                        <Textarea
                            id="support-change-sql"
                            rows={5}
                            className="font-mono text-sm"
                            value={sql}
                            onChange={(event) => setSql(event.target.value)}
                            aria-invalid={errors.sql ? true : undefined}
                            placeholder="UPDATE hrms.departments SET name = 'Keuangan dan Pajak' WHERE code = 'KEU'"
                            spellCheck={false}
                        />
                        {errors.sql && <FieldError>{errors.sql}</FieldError>}
                    </Field>
                    {needsCode && (
                        <Field data-invalid={errors.code ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="support-change-code">Kode authenticator</FieldLabel>
                            <InputOTP id="support-change-code" maxLength={6} value={code} onChange={setCode}>
                                <InputOTPGroup>
                                    <InputOTPSlot index={0} />
                                    <InputOTPSlot index={1} />
                                    <InputOTPSlot index={2} />
                                </InputOTPGroup>
                                <InputOTPSeparator />
                                <InputOTPGroup>
                                    <InputOTPSlot index={3} />
                                    <InputOTPSlot index={4} />
                                    <InputOTPSlot index={5} />
                                </InputOTPGroup>
                            </InputOTP>
                            <FieldDescription>Sekali dalam 15 menit.</FieldDescription>
                            {errors.code && <FieldError>{errors.code}</FieldError>}
                        </Field>
                    )}
                    <div>
                        <Button
                            type="submit"
                            disabled={processing || sql.trim() === '' || (needsCode && code.length !== 6)}
                        >
                            {processing ? <Spinner /> : <Pencil />}
                            Ajukan dan uji coba
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>
    );
}

function StatementCard({
    statement,
    answer,
    onShow,
    readable,
}: {
    statement: StatementRow;
    answer: Answer | 'gone' | undefined;
    onShow: () => void;
    readable: boolean;
}) {
    const [tone, label] = states[statement.status];

    return (
        <Card>
            <CardHeader>
                <CardTitle className="flex flex-wrap items-center gap-2 text-sm">
                    <StatusBadge tone={tone}>{label}</StatusBadge>
                    <span className="text-xs font-normal text-muted-foreground">
                        {when(statement.createdAt)}
                        {statement.durationMs !== null && ` · ${statement.durationMs} md`}
                        {statement.rowCount !== null && ` · ${statement.rowCount} baris`}
                    </span>
                </CardTitle>
            </CardHeader>
            <CardContent className="grid gap-3">
                <pre className="max-h-48 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap">
                    {statement.sql}
                </pre>
                {statement.refusal && <Notice tone="warning">{statement.refusal}</Notice>}
                {statement.unavailable && (
                    <Notice tone="warning" title="Kolom tidak tersedia">
                        Pernyataan meminta kolom atau tabel yang tertutup untuk sesi ini. Kolom sensitif tidak
                        ditampilkan sebagai topeng; hanya sesi dengan data sensitif yang bisa membacanya.
                    </Notice>
                )}
                {statement.error && !statement.unavailable && <Notice tone="danger">{statement.error}</Notice>}
                {statement.status === 'done' && readable && answer === undefined && (
                    <div>
                        <Button size="sm" variant="outline" onClick={onShow}>
                            <ShieldCheck />
                            Tampilkan hasil
                        </Button>
                    </div>
                )}
                {statement.status === 'done' && answer === 'gone' && (
                    <p className="text-sm text-muted-foreground">
                        Hasilnya sudah dibuang (disimpan hanya 10 menit). Jalankan lagi bila perlu.
                    </p>
                )}
                {statement.status === 'done' && answer && answer !== 'gone' && <Answers answer={answer} />}
            </CardContent>
        </Card>
    );
}

function Answers({ answer }: { answer: Answer }) {
    return (
        <div className="grid gap-2">
            {answer.truncated && (
                <Notice tone="warning">Hanya 1.000 baris pertama yang ditampilkan; sisanya terpotong.</Notice>
            )}
            <div className="max-h-96 overflow-auto rounded-md border">
                <Table>
                    <TableHeader>
                        <TableRow>
                            {answer.columns.map((column, index) => (
                                <TableHead key={`${column}-${index}`} className="font-mono text-xs">
                                    {column}
                                </TableHead>
                            ))}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {answer.rows.map((row, index) => (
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
            <p className="text-xs text-muted-foreground">Waktu pada hasil memakai zona UTC.</p>
        </div>
    );
}

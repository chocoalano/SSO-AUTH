import { Banknote, Ellipsis, Grid2x2, Network, PackagePlus, Pencil, Power, PowerOff, Server } from 'lucide-react';
import { useState } from 'react';

import { Stat, Stats } from '@/components/console/stat';
import { rupiah } from '@/components/console/money';
import { Notice } from '@/components/notice';
import { StatusBadge } from '@/components/status-badge';
import { ChangeDialog, ReasonFields, canSend, proof, useChange } from '@/components/superadmin/change';
import type { Admin } from '@/components/superadmin/types';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Spinner } from '@/components/ui/spinner';
import { Textarea } from '@/components/ui/textarea';
import SuperadminLayout from '@/layouts/SuperadminLayout';

type Group = 'fondasi' | 'operasional' | 'penjualan';

interface App {
    code: string;
    area: string;
    summary: string;
    group: Group;
    requires: string[];
    dependents: string[];
    retired: boolean;
    price: number | null;
    credits: number | null;
    tenants: number;
    clients: number;
}

interface Props {
    admin: Admin;
    applications: App[];
    paymentsEnabled: boolean;
}

const groups: Record<Group, { label: string; hint: string }> = {
    fondasi: { label: 'Fondasi', hint: 'Dipakai semua aplikasi lain.' },
    operasional: { label: 'Operasional', hint: 'Menjalankan kegiatan sehari-hari.' },
    penjualan: { label: 'Penjualan', hint: 'Menghadap pelanggan.' },
};

export default function Applications({ admin, applications, paymentsEnabled }: Props) {
    const [adding, setAdding] = useState(false);
    const offered = applications.filter((app) => !app.retired);
    const priced = offered.filter((app) => app.price !== null).length;

    return (
        <SuperadminLayout
            title="Katalog aplikasi"
            subtitle="Aplikasi yang ditawarkan ke tenant, prasyaratnya, dan harganya. Perubahan berlaku untuk semua tenant."
            actions={
                <Button size="sm" onClick={() => setAdding(true)}>
                    <PackagePlus /> Tambah aplikasi
                </Button>
            }
        >
            <div className="grid gap-6">
                {!paymentsEnabled && (
                    <Notice tone="info">
                        Pembayaran belum diaktifkan, jadi harga di bawah belum ditagihkan. Tenant bisa mengaktifkan
                        aplikasi tanpa membayar.
                    </Notice>
                )}

                <Stats>
                    <Stat
                        label="Ditawarkan"
                        value={offered.length}
                        icon={Grid2x2}
                        hint={`${applications.length - offered.length} dihentikan`}
                    />
                    <Stat
                        label="Berbayar"
                        value={`${priced}/${offered.length}`}
                        icon={Banknote}
                        meter={offered.length === 0 ? 0 : (priced / offered.length) * 100}
                        hint="Aplikasi dengan harga bulanan, sisanya gratis"
                    />
                    <Stat
                        label="Dipakai tenant"
                        value={applications.reduce((sum, app) => sum + app.tenants, 0)}
                        icon={Server}
                        hint="Total aktivasi di semua tenant"
                    />
                    <Stat
                        label="Tersambung SSO"
                        value={applications.filter((app) => app.clients > 0).length}
                        icon={Network}
                        hint="Aplikasi dengan klien terdaftar"
                    />
                </Stats>

                {(Object.keys(groups) as Group[]).map((group) => {
                    const items = applications.filter((app) => app.group === group);

                    return (
                        <section key={group} aria-labelledby={`group-${group}`} className="grid gap-3">
                            <div>
                                <h2 id={`group-${group}`} className="text-lg font-semibold">
                                    {groups[group].label}
                                </h2>
                                <p className="text-sm text-muted-foreground">{groups[group].hint}</p>
                            </div>
                            {items.length === 0 ? (
                                <p className="text-sm text-muted-foreground">Belum ada aplikasi di kelompok ini.</p>
                            ) : (
                                <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                                    {items.map((app) => (
                                        <AppCard key={app.code} admin={admin} app={app} all={applications} />
                                    ))}
                                </div>
                            )}
                        </section>
                    );
                })}
            </div>

            <ApplicationSheet admin={admin} all={applications} open={adding} onOpenChange={setAdding} />
        </SuperadminLayout>
    );
}

function AppCard({ admin, app, all }: { admin: Admin; app: App; all: App[] }) {
    const [editing, setEditing] = useState(false);
    const [pricing, setPricing] = useState(false);
    const [retiring, setRetiring] = useState(false);
    const [amount, setAmount] = useState(app.price === null ? '' : String(app.price));
    const [credits, setCredits] = useState(app.credits === null ? '' : String(app.credits));
    const path = `/superadmin/applications/${app.code}`;

    return (
        <Card className={app.retired ? 'opacity-80' : undefined}>
            <CardHeader>
                <CardTitle className="flex flex-wrap items-center gap-2">
                    {app.code}
                    {app.retired && <StatusBadge tone="neutral">Dihentikan</StatusBadge>}
                </CardTitle>
                <CardDescription>{app.area}</CardDescription>
                <div className="col-start-2 row-span-2 row-start-1 self-start justify-self-end">
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button variant="ghost" size="icon-sm" aria-label={`Aksi untuk ${app.code}`}>
                                <Ellipsis />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                            <DropdownMenuItem onSelect={() => setEditing(true)}>
                                <Pencil /> Ubah detail
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={() => setPricing(true)}>
                                <Banknote /> Atur harga
                            </DropdownMenuItem>
                            <DropdownMenuSeparator />
                            <DropdownMenuItem
                                variant={app.retired ? 'default' : 'destructive'}
                                onSelect={() => setRetiring(true)}
                            >
                                {app.retired ? <Power /> : <PowerOff />}
                                {app.retired ? 'Tawarkan lagi' : 'Hentikan penawaran'}
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            </CardHeader>
            <CardContent className="grid gap-3 text-sm">
                <p className="text-muted-foreground">{app.summary}</p>
                <div className="flex flex-wrap items-center gap-1.5">
                    <span className="text-xs text-muted-foreground">Butuh:</span>
                    {app.requires.length === 0 ? (
                        <span className="text-xs">tidak ada</span>
                    ) : (
                        app.requires.map((code) => (
                            <Badge key={code} variant="secondary">
                                {code}
                            </Badge>
                        ))
                    )}
                </div>
                {app.dependents.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs text-muted-foreground">Dibutuhkan oleh:</span>
                        {app.dependents.map((code) => (
                            <Badge key={code} variant="outline">
                                {code}
                            </Badge>
                        ))}
                    </div>
                )}
            </CardContent>
            <CardFooter className="mt-auto flex flex-wrap items-center justify-between gap-2 border-t pt-4 text-sm">
                <span className="font-medium tabular-nums">
                    {app.price === null ? 'Gratis' : `${rupiah(app.price)}/bln`}
                    {app.credits !== null && (
                        <span className="block text-xs font-normal text-muted-foreground">
                            {app.credits.toLocaleString('id-ID')} kredit/bln
                        </span>
                    )}
                </span>
                <span className="text-xs text-muted-foreground">
                    {app.tenants} tenant · {app.clients} klien SSO
                </span>
            </CardFooter>

            <ApplicationSheet admin={admin} all={all} app={app} open={editing} onOpenChange={setEditing} />
            <ChangeDialog
                admin={admin}
                open={pricing}
                onOpenChange={setPricing}
                title={`Harga ${app.code}`}
                description="Harga bulanan dalam rupiah, per tenant. Isi 0 untuk membuatnya gratis. Langganan yang sudah dibayar tidak berubah."
                action="Simpan harga"
                method="put"
                url={`${path}/price`}
                data={{ amount: Number(amount), ...(credits ? { monthly_credits: Number(credits) } : {}) }}
                ready={amount !== ''}
            >
                <Field className="gap-2">
                    <FieldLabel htmlFor={`price-${app.code}`}>Harga per bulan (Rp)</FieldLabel>
                    <Input
                        id={`price-${app.code}`}
                        inputMode="numeric"
                        value={amount}
                        onChange={(event) => setAmount(event.target.value.replace(/\D/g, ''))}
                        placeholder="0"
                    />
                    <FieldDescription>{amount ? rupiah(Number(amount)) : 'Belum diisi'}</FieldDescription>
                </Field>
                <Field className="gap-2">
                    <FieldLabel htmlFor={`credits-${app.code}`}>Kuota kredit per bulan</FieldLabel>
                    <Input
                        id={`credits-${app.code}`}
                        inputMode="numeric"
                        value={credits}
                        onChange={(event) => setCredits(event.target.value.replace(/\D/g, ''))}
                        placeholder="Tanpa kuota"
                    />
                    <FieldDescription>
                        Jatah kredit AI tiap tenant per bulan langganan. Wajib untuk aplikasi yang punya halaman
                        tagihan. Dikosongkan berarti kuota lama tetap dipakai.
                    </FieldDescription>
                </Field>
            </ChangeDialog>
            <ChangeDialog
                admin={admin}
                open={retiring}
                onOpenChange={setRetiring}
                title={app.retired ? `Tawarkan ${app.code} lagi?` : `Hentikan penawaran ${app.code}?`}
                description={
                    app.retired
                        ? 'Aplikasi muncul lagi di katalog dan bisa diaktifkan tenant mana pun.'
                        : 'Tenant yang sudah memakainya tetap bisa memakainya, tetapi tenant lain tidak bisa mengaktifkannya. Tidak bisa dilakukan bila aplikasi lain masih membutuhkannya.'
                }
                action={app.retired ? 'Tawarkan lagi' : 'Hentikan'}
                destructive={!app.retired}
                method={app.retired ? 'delete' : 'post'}
                url={`${path}/retirement`}
            />
        </Card>
    );
}

/** Adds an application, or changes the details of one. */
function ApplicationSheet({
    admin,
    all,
    app,
    open,
    onOpenChange,
}: {
    admin: Admin;
    all: App[];
    app?: App;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { send, processing, errors, clear } = useChange();
    const [code, setCode] = useState('');
    const [area, setArea] = useState(app?.area ?? '');
    const [summary, setSummary] = useState(app?.summary ?? '');
    const [group, setGroup] = useState<Group>(app?.group ?? 'operasional');
    const [requires, setRequires] = useState<string[]>(app?.requires ?? []);
    const [reason, setReason] = useState('');
    const [otp, setOtp] = useState('');
    const choices = all.filter((other) => other.code !== app?.code && !other.retired);

    const close = (next: boolean) => {
        if (!next) {
            clear();
            setReason('');
            setOtp('');
        }
        onOpenChange(next);
    };

    return (
        <Sheet open={open} onOpenChange={close}>
            <SheetContent className="w-full overflow-y-auto sm:max-w-lg">
                <form
                    noValidate
                    className="flex min-h-full flex-col"
                    onSubmit={(event) => {
                        event.preventDefault();
                        send(
                            app ? 'put' : 'post',
                            app ? `/superadmin/applications/${app.code}` : '/superadmin/applications',
                            {
                                ...(app ? {} : { app_code: code }),
                                area,
                                summary,
                                group,
                                requires,
                                ...proof(reason, otp),
                            },
                            () => close(false),
                        );
                    }}
                >
                    <SheetHeader>
                        <SheetTitle>{app ? `Ubah ${app.code}` : 'Tambah aplikasi'}</SheetTitle>
                        <SheetDescription>
                            {app
                                ? 'Prasyarat tidak bisa diubah selama masih ada tenant yang memakai aplikasi ini.'
                                : 'Aplikasi baru langsung bisa diaktifkan tenant. Kodenya tidak bisa diganti setelah ini.'}
                        </SheetDescription>
                    </SheetHeader>
                    <FieldGroup className="flex-1 gap-4 px-4">
                        {!app && (
                            <Field data-invalid={errors.app_code ? true : undefined} className="gap-2">
                                <FieldLabel htmlFor="app-code">Kode</FieldLabel>
                                <Input
                                    id="app-code"
                                    value={code}
                                    onChange={(event) => setCode(event.target.value.toUpperCase())}
                                    maxLength={10}
                                    placeholder="DMS"
                                    aria-invalid={errors.app_code ? true : undefined}
                                />
                                <FieldDescription>
                                    2–10 huruf atau angka, diawali huruf. Menjadi nama skema database.
                                </FieldDescription>
                                {errors.app_code && <FieldError>{errors.app_code}</FieldError>}
                            </Field>
                        )}
                        <Field data-invalid={errors.area ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="app-area">Nama bidang</FieldLabel>
                            <Input
                                id="app-area"
                                value={area}
                                onChange={(event) => setArea(event.target.value)}
                                placeholder="Arsip dokumen"
                                aria-invalid={errors.area ? true : undefined}
                            />
                            {errors.area && <FieldError>{errors.area}</FieldError>}
                        </Field>
                        <Field data-invalid={errors.summary ? true : undefined} className="gap-2">
                            <FieldLabel htmlFor="app-summary">Keterangan</FieldLabel>
                            <Textarea
                                id="app-summary"
                                rows={3}
                                value={summary}
                                onChange={(event) => setSummary(event.target.value)}
                                aria-invalid={errors.summary ? true : undefined}
                            />
                            {errors.summary && <FieldError>{errors.summary}</FieldError>}
                        </Field>
                        <Field className="gap-2">
                            <FieldLabel htmlFor="app-group">Kelompok</FieldLabel>
                            <Select value={group} onValueChange={(value) => setGroup(value as Group)}>
                                <SelectTrigger id="app-group" className="w-full">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {(Object.keys(groups) as Group[]).map((key) => (
                                        <SelectItem key={key} value={key}>
                                            {groups[key].label}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </Field>
                        <Field data-invalid={errors.requires ? true : undefined} className="gap-2">
                            <FieldLabel>Membutuhkan</FieldLabel>
                            <div className="grid gap-2 rounded-lg border p-3">
                                {choices.length === 0 && (
                                    <p className="text-sm text-muted-foreground">Belum ada aplikasi lain.</p>
                                )}
                                {choices.map((other) => (
                                    <Label key={other.code} className="gap-2 text-sm font-normal">
                                        <Checkbox
                                            checked={requires.includes(other.code)}
                                            onCheckedChange={(checked) =>
                                                setRequires(
                                                    checked
                                                        ? [...requires, other.code]
                                                        : requires.filter((item) => item !== other.code),
                                                )
                                            }
                                        />
                                        <span className="font-medium">{other.code}</span>
                                        <span className="text-muted-foreground">{other.area}</span>
                                    </Label>
                                ))}
                            </div>
                            {errors.requires && <FieldError>{errors.requires}</FieldError>}
                        </Field>
                        <ReasonFields
                            admin={admin}
                            reason={reason}
                            onReason={setReason}
                            code={otp}
                            onCode={setOtp}
                            errors={errors}
                            shown={['app_code', 'area', 'summary', 'requires']}
                        />
                    </FieldGroup>
                    <SheetFooter className="flex-row justify-end">
                        <Button type="button" variant="outline" onClick={() => close(false)}>
                            Batal
                        </Button>
                        <Button type="submit" disabled={processing || !canSend(admin, reason, otp)}>
                            {processing && <Spinner />}
                            {app ? 'Simpan perubahan' : 'Tambahkan'}
                        </Button>
                    </SheetFooter>
                </form>
            </SheetContent>
        </Sheet>
    );
}

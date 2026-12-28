import { Form, router } from '@inertiajs/react';
import { Archive, ArchiveRestore, Building2, MapPin, MoreHorizontal, Pencil, Plus } from 'lucide-react';
import type { ReactNode } from 'react';
import { useState } from 'react';

import { Stat, Stats } from '@/components/console/stat';
import { shortDate } from '@/components/console/time';
import type { ConsoleShell } from '@/components/console/types';
import { SubmitButton, TextField } from '@/components/fields';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardFooter, CardHeader } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/components/ui/empty';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Company {
    id: number;
    code: string;
    name: string;
    archived: boolean;
    createdAt: string;
    branches: { id: number; name: string }[];
}

type Editing = { kind: 'company' } | { kind: 'name' | 'branch'; company: Company };

export default function Companies({ console, companies }: { console: ConsoleShell; companies: Company[] }) {
    const root = `/t/${console.tenant!.slug}/companies`;
    const ready = console.tenant!.status === 'active';
    const editable = console.canManage && ready;
    const [editing, setEditing] = useState<Editing | null>(null);

    const running = companies.filter((company) => !company.archived);
    const branches = running.reduce((sum, company) => sum + company.branches.length, 0);

    return (
        <ConsoleLayout
            title="Perusahaan"
            subtitle="Badan usaha di tenant ini beserta cabangnya."
            actions={
                editable && (
                    <Button onClick={() => setEditing({ kind: 'company' })}>
                        <Plus /> Tambah perusahaan
                    </Button>
                )
            }
        >
            <Stats>
                <Stat label="Perusahaan aktif" value={running.length} hint="Dipakai semua aplikasi" icon={Building2} />
                <Stat label="Cabang" value={branches} hint="Di perusahaan yang aktif" icon={MapPin} />
                <Stat
                    label="Diarsipkan"
                    value={companies.length - running.length}
                    hint="Bisa dipulihkan kapan saja"
                    icon={Archive}
                />
            </Stats>

            {companies.length === 0 && (
                <Empty className="mt-6 border bg-background">
                    <EmptyHeader>
                        <EmptyMedia variant="icon">
                            <Building2 />
                        </EmptyMedia>
                        <EmptyTitle>{ready ? 'Belum ada perusahaan.' : 'Menunggu database tenant siap.'}</EmptyTitle>
                        <EmptyDescription>
                            Perusahaan dan cabang diisi sekali di sini, lalu dikenali oleh aplikasi yang tersambung.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
            )}

            <ul className="mt-6 grid gap-4 lg:grid-cols-2">
                {companies.map((company) => (
                    <li key={company.id} data-company={company.code}>
                        <Card className={company.archived ? 'h-full gap-4 bg-muted/50' : 'h-full gap-4'}>
                            <CardHeader className="flex items-start gap-3">
                                <span className="flex h-11 min-w-11 items-center justify-center rounded-lg bg-primary px-2 text-sm font-semibold text-primary-foreground">
                                    {company.code}
                                </span>
                                <div className="min-w-0 flex-1">
                                    <h2 className="font-semibold">{company.name}</h2>
                                    <p className="text-sm text-muted-foreground">
                                        Dibuat {shortDate(company.createdAt)}
                                    </p>
                                </div>
                                {company.archived && <Badge variant="secondary">Diarsipkan</Badge>}
                                {editable && !company.archived && (
                                    <DropdownMenu>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                variant="ghost"
                                                size="icon-sm"
                                                aria-label={`Tindakan untuk ${company.name}`}
                                            >
                                                <MoreHorizontal />
                                            </Button>
                                        </DropdownMenuTrigger>
                                        <DropdownMenuContent align="end" className="w-44">
                                            <DropdownMenuItem onSelect={() => setEditing({ kind: 'name', company })}>
                                                <Pencil /> Ubah nama
                                            </DropdownMenuItem>
                                            <DropdownMenuItem
                                                onSelect={() =>
                                                    router.post(
                                                        `${root}/${company.id}/archive`,
                                                        {},
                                                        { preserveScroll: true },
                                                    )
                                                }
                                            >
                                                <Archive /> Arsipkan
                                            </DropdownMenuItem>
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                )}
                            </CardHeader>
                            <CardContent className="flex-1">
                                <h3 className="text-xs font-medium text-muted-foreground">
                                    Cabang ({company.branches.length})
                                </h3>
                                {company.branches.length === 0 ? (
                                    <p className="mt-2 text-sm text-muted-foreground">Belum ada cabang.</p>
                                ) : (
                                    <ul className="mt-2 flex flex-wrap gap-2">
                                        {company.branches.map((branch) => (
                                            <li key={branch.id}>
                                                <Badge variant="outline">
                                                    <MapPin /> {branch.name}
                                                </Badge>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </CardContent>
                            {editable && (
                                <CardFooter className="border-t">
                                    {company.archived ? (
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            onClick={() =>
                                                router.delete(`${root}/${company.id}/archive`, {
                                                    preserveScroll: true,
                                                })
                                            }
                                        >
                                            <ArchiveRestore /> Pulihkan
                                        </Button>
                                    ) : (
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            onClick={() => setEditing({ kind: 'branch', company })}
                                        >
                                            <Plus /> Tambah cabang
                                        </Button>
                                    )}
                                </CardFooter>
                            )}
                        </Card>
                    </li>
                ))}
            </ul>

            <Dialog open={editing !== null} onOpenChange={(open) => !open && setEditing(null)}>
                <DialogContent>
                    {editing?.kind === 'company' && (
                        <CompanyForm
                            title="Tambah perusahaan"
                            description="Kode tidak bisa diubah setelah dibuat."
                            action={root}
                            submit="Simpan perusahaan"
                            onDone={() => setEditing(null)}
                        >
                            {(errors) => (
                                <>
                                    <TextField
                                        label="Kode"
                                        name="code"
                                        placeholder="MJ"
                                        maxLength={12}
                                        error={errors.code}
                                    />
                                    <TextField
                                        label="Nama"
                                        id="company-name"
                                        name="name"
                                        placeholder="PT Maju Jaya Abadi"
                                        error={errors.name}
                                    />
                                </>
                            )}
                        </CompanyForm>
                    )}
                    {editing?.kind === 'name' && (
                        <CompanyForm
                            title="Ubah nama perusahaan"
                            description={`Kode ${editing.company.code} tetap sama.`}
                            action={`${root}/${editing.company.id}`}
                            method="put"
                            submit="Simpan nama"
                            onDone={() => setEditing(null)}
                        >
                            {(errors) => (
                                <TextField
                                    label="Nama perusahaan"
                                    id="company-name"
                                    name="name"
                                    defaultValue={editing.company.name}
                                    error={errors.name}
                                />
                            )}
                        </CompanyForm>
                    )}
                    {editing?.kind === 'branch' && (
                        <CompanyForm
                            title="Tambah cabang"
                            description={`Cabang baru untuk ${editing.company.name}.`}
                            action={`${root}/${editing.company.id}/branches`}
                            submit="Simpan cabang"
                            onDone={() => setEditing(null)}
                        >
                            {(errors) => (
                                <TextField
                                    label="Nama cabang"
                                    id="branch-name"
                                    name="name"
                                    placeholder="Surabaya"
                                    error={errors.name}
                                />
                            )}
                        </CompanyForm>
                    )}
                </DialogContent>
            </Dialog>
        </ConsoleLayout>
    );
}

interface CompanyFormProps {
    title: string;
    description: string;
    action: string;
    method?: 'post' | 'put';
    submit: string;
    onDone: () => void;
    children: (errors: Record<string, string>) => ReactNode;
}

function CompanyForm({ title, description, action, method = 'post', submit, onDone, children }: CompanyFormProps) {
    return (
        <>
            <DialogHeader>
                <DialogTitle>{title}</DialogTitle>
                <DialogDescription>{description}</DialogDescription>
            </DialogHeader>
            <Form
                action={action}
                method={method}
                noValidate
                options={{ preserveScroll: true }}
                onSuccess={onDone}
                className="grid gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        {children(errors)}
                        <SubmitButton processing={processing}>{submit}</SubmitButton>
                    </>
                )}
            </Form>
        </>
    );
}

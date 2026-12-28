import { Form, Link } from '@inertiajs/react';
import { ArrowRight, Grid2x2, MailOpen, Plus, Users } from 'lucide-react';
import { useState } from 'react';

import type { ConsoleShell, Role } from '@/components/console/types';
import { roleLabels, tenantStatusLabels } from '@/components/console/types';
import { SubmitButton, TextField } from '@/components/fields';
import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import ConsoleLayout from '@/layouts/ConsoleLayout';

interface Props {
    console: ConsoleShell;
    invitations: { id: number; tenant: string; role: Role }[];
    sizes: Record<string, { members: number; applications: number }>;
}

const slugFrom = (name: string) =>
    name
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-+/, '')
        .slice(0, 40)
        .replace(/-+$/, '');

const explanation = 'Satu tenant untuk satu grup usaha. Datanya disimpan di database terpisah.';

export default function Tenants({ console, invitations, sizes }: Props) {
    const empty = console.tenants.length === 0;

    return (
        <ConsoleLayout
            title="Tenant Anda"
            subtitle="Satu tenant untuk satu grup usaha, berisi perusahaan-perusahaannya."
            actions={
                !empty && (
                    <Dialog>
                        <DialogTrigger asChild>
                            <Button>
                                <Plus /> Buat tenant
                            </Button>
                        </DialogTrigger>
                        <DialogContent>
                            <DialogHeader>
                                <DialogTitle>Buat tenant</DialogTitle>
                                <DialogDescription>{explanation}</DialogDescription>
                            </DialogHeader>
                            <TenantForm />
                        </DialogContent>
                    </Dialog>
                )
            }
        >
            {invitations.length > 0 && (
                <Card className="mb-5 border-primary">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2">
                            <MailOpen className="size-5" /> Undangan untuk Anda
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <ul className="divide-y">
                            {invitations.map((invitation) => (
                                <li
                                    key={invitation.id}
                                    className="flex flex-wrap items-center justify-between gap-3 py-3 first:pt-0 last:pb-0"
                                >
                                    <span>
                                        <strong className="font-semibold">{invitation.tenant}</strong> · sebagai{' '}
                                        {roleLabels[invitation.role]}
                                    </span>
                                    <Button asChild size="sm">
                                        <Link href={`/invitations/${invitation.id}`} method="put" as="button">
                                            Terima
                                        </Link>
                                    </Button>
                                </li>
                            ))}
                        </ul>
                    </CardContent>
                </Card>
            )}

            {empty ? (
                <Card className="mx-auto max-w-md">
                    <CardHeader>
                        <CardTitle>Buat tenant pertama</CardTitle>
                        <CardDescription>{explanation}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <TenantForm />
                    </CardContent>
                </Card>
            ) : (
                <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                    {console.tenants.map((tenant) => (
                        <li key={tenant.slug}>
                            <Link href={`/t/${tenant.slug}`} className="group block h-full rounded-xl">
                                <Card className="h-full gap-5 transition group-hover:border-primary/40 group-hover:shadow-md">
                                    <CardHeader className="flex items-start gap-3">
                                        <span className="flex size-12 shrink-0 items-center justify-center rounded-lg bg-primary text-lg font-semibold text-primary-foreground">
                                            {tenant.name.charAt(0).toUpperCase()}
                                        </span>
                                        <div className="min-w-0 flex-1">
                                            <h2 className="truncate font-semibold">{tenant.name}</h2>
                                            <p className="truncate text-sm text-muted-foreground">{tenant.slug}</p>
                                        </div>
                                        <StatusBadge
                                            tone={
                                                tenant.status === 'active'
                                                    ? 'success'
                                                    : tenant.status === 'failed' || tenant.status === 'suspended'
                                                      ? 'danger'
                                                      : 'warning'
                                            }
                                        >
                                            {tenantStatusLabels[tenant.status]}
                                        </StatusBadge>
                                    </CardHeader>
                                    <CardContent className="flex flex-wrap gap-x-5 gap-y-1 text-sm text-muted-foreground">
                                        <span className="flex items-center gap-1.5">
                                            <Users className="size-4" /> {sizes[tenant.slug]?.members ?? 0} anggota
                                        </span>
                                        <span className="flex items-center gap-1.5">
                                            <Grid2x2 className="size-4" /> {sizes[tenant.slug]?.applications ?? 0}{' '}
                                            aplikasi
                                        </span>
                                    </CardContent>
                                    <CardContent className="mt-auto flex items-center justify-between border-t pt-4 text-sm">
                                        <span className="text-muted-foreground">Anda {roleLabels[tenant.role]}</span>
                                        <span className="flex items-center gap-1 font-medium">
                                            Buka console
                                            <ArrowRight className="size-4 transition group-hover:translate-x-1" />
                                        </span>
                                    </CardContent>
                                </Card>
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </ConsoleLayout>
    );
}

function TenantForm() {
    const [name, setName] = useState('');
    const [slug, setSlug] = useState<string | null>(null);

    return (
        <Form action="/tenants" method="post" noValidate className="grid gap-4">
            {({ errors, processing }) => (
                <>
                    <TextField
                        label="Nama"
                        name="name"
                        placeholder="PT Maju Jaya"
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        error={errors.name}
                    />
                    <TextField
                        label="Alamat di console"
                        name="slug"
                        value={slug ?? slugFrom(name)}
                        onChange={(event) => setSlug(event.target.value)}
                        hint="Tidak bisa diubah setelah dibuat."
                        error={errors.slug}
                    />
                    <SubmitButton processing={processing}>Buat tenant</SubmitButton>
                </>
            )}
        </Form>
    );
}

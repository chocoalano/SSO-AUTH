import { Form, Link, usePage } from '@inertiajs/react';
import { KeyRound } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { shortDate } from '@/components/console/time';
import { PasswordField, SubmitButton } from '@/components/fields';
import { Notice } from '@/components/notice';
import type { Choice } from '@/components/social';
import { NetworkIcon } from '@/components/social';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';

interface Props {
    hasPassword: boolean;
    passwordChangedAt: string | null;
    connections: (Choice & { connected: boolean })[];
}

export function SignInMethods({ hasPassword, passwordChangedAt, connections }: Props) {
    const { errors } = usePage().props;
    const shown = connections.filter((connection) => connection.ready || connection.connected);

    return (
        <Card>
            <CardHeader>
                <CardTitle>Cara masuk</CardTitle>
                <CardDescription>Semua yang bisa dipakai untuk masuk ke akun ini.</CardDescription>
            </CardHeader>
            <CardContent>
                {errors.social && (
                    <Notice tone="danger" className="mb-3">
                        {errors.social}
                    </Notice>
                )}
                <ul className="divide-y rounded-lg border">
                    <Method
                        icon={<KeyRound className="size-5" />}
                        name="Password"
                        detail={
                            !hasPassword
                                ? 'Belum dibuat. Keluar, lalu pakai “Lupa password” untuk membuatnya.'
                                : passwordChangedAt
                                  ? `Terakhir diganti ${shortDate(passwordChangedAt)}`
                                  : 'Dipakai bersama email Anda'
                        }
                    >
                        {hasPassword && <ChangePassword />}
                    </Method>
                    {shown.map((connection) => (
                        <Method
                            key={connection.key}
                            icon={<NetworkIcon network={connection.key} />}
                            name={connection.label}
                            detail={connection.connected ? 'Terhubung' : 'Belum terhubung'}
                        >
                            {connection.connected ? (
                                <Button asChild variant="ghost" size="sm" className="text-destructive">
                                    <Link
                                        href={`/account/social/${connection.key}`}
                                        method="delete"
                                        as="button"
                                        preserveScroll
                                    >
                                        Putuskan
                                    </Link>
                                </Button>
                            ) : (
                                <Button asChild variant="outline" size="sm">
                                    <a href={`/auth/${connection.key}/redirect`}>Hubungkan</a>
                                </Button>
                            )}
                        </Method>
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
}

function Method({
    icon,
    name,
    detail,
    children,
}: {
    icon: ReactNode;
    name: string;
    detail: string;
    children: ReactNode;
}) {
    return (
        <li className="flex items-center gap-3 p-4">
            <span className="flex size-10 shrink-0 items-center justify-center rounded-lg border bg-muted">{icon}</span>
            <div className="min-w-0 flex-1">
                <p className="text-sm font-medium">{name}</p>
                <p className="text-sm text-muted-foreground">{detail}</p>
            </div>
            {children}
        </li>
    );
}

function ChangePassword() {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                <Button variant="outline" size="sm">
                    Ganti
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Ganti password</DialogTitle>
                    <DialogDescription>Perangkat dan aplikasi lain akan dikeluarkan.</DialogDescription>
                </DialogHeader>
                <Form
                    action="/account/password"
                    method="put"
                    noValidate
                    resetOnSuccess
                    resetOnError
                    onSuccess={() => setOpen(false)}
                    className="grid gap-4"
                >
                    {({ errors, processing }) => (
                        <>
                            <PasswordField
                                label="Password sekarang"
                                name="current_password"
                                autoComplete="current-password"
                                error={errors.current_password}
                            />
                            <PasswordField
                                label="Password baru"
                                name="password"
                                autoComplete="new-password"
                                hint="Minimal 8 karakter."
                                error={errors.password}
                            />
                            <PasswordField
                                label="Ulangi password baru"
                                name="password_confirmation"
                                autoComplete="new-password"
                            />
                            <DialogFooter>
                                <DialogClose asChild>
                                    <Button type="button" variant="ghost">
                                        Batal
                                    </Button>
                                </DialogClose>
                                <SubmitButton processing={processing} size="default">
                                    Ganti password
                                </SubmitButton>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}

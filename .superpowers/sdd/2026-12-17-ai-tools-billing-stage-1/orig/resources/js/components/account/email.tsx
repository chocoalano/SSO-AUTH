import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';

import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import { Notice } from '@/components/notice';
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
    email: string;
    pendingEmail: string | null;
    hasPassword: boolean;
    emailVerified: boolean;
}

export function EmailCard({ email, pendingEmail, hasPassword, emailVerified }: Props) {
    const canChange = hasPassword && emailVerified;

    return (
        <Card>
            <CardHeader>
                <CardTitle>Email</CardTitle>
                <CardDescription>Dipakai untuk masuk dan menerima pemberitahuan.</CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <p className="min-w-0 text-sm font-medium break-all">{email}</p>
                    {canChange && <ChangeEmail />}
                </div>
                {pendingEmail && (
                    <Notice title={`Menunggu konfirmasi dari ${pendingEmail}`}>
                        Email berubah setelah tautan di kotak masuk itu dibuka. Tautan berlaku 60 menit.{' '}
                        <Button asChild variant="link" className="h-auto p-0 align-baseline text-foreground underline">
                            <Link href="/account/email" method="delete" as="button" preserveScroll>
                                Batalkan
                            </Link>
                        </Button>
                    </Notice>
                )}
                {!canChange && (
                    <p className="text-sm text-muted-foreground">
                        {emailVerified
                            ? 'Buat password dulu lewat “Lupa password” untuk bisa mengganti email.'
                            : 'Verifikasi email ini dulu untuk bisa menggantinya.'}
                    </p>
                )}
            </CardContent>
        </Card>
    );
}

function ChangeEmail() {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                <Button variant="outline" size="sm">
                    Ganti email
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Ganti email</DialogTitle>
                    <DialogDescription>
                        Kami kirim tautan ke alamat baru dan pemberitahuan ke alamat lama.
                    </DialogDescription>
                </DialogHeader>
                <Form
                    action="/account/email"
                    method="post"
                    noValidate
                    resetOnError={['current_password']}
                    onSuccess={() => setOpen(false)}
                    options={{ preserveScroll: true }}
                    className="grid gap-4"
                >
                    {({ errors, processing }) => (
                        <>
                            <TextField
                                label="Email baru"
                                name="email"
                                type="email"
                                autoComplete="email"
                                error={errors.email}
                            />
                            <PasswordField
                                label="Password sekarang"
                                name="current_password"
                                id="email_current_password"
                                autoComplete="current-password"
                                error={errors.current_password}
                            />
                            <DialogFooter>
                                <DialogClose asChild>
                                    <Button type="button" variant="ghost">
                                        Batal
                                    </Button>
                                </DialogClose>
                                <SubmitButton processing={processing} size="default">
                                    Kirim tautan
                                </SubmitButton>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}

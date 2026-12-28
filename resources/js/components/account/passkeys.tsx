import { Form, router } from '@inertiajs/react';
import { Fingerprint } from 'lucide-react';
import { useState } from 'react';
import type { SubmitEvent } from 'react';

import type { Passkey } from '@/components/account/types';
import { shortDate } from '@/components/console/time';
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
import { createPasskey, usePasskeySupport, xsrfToken } from '@/lib/passkey';

interface Props {
    passkeys: Passkey[];
    hasPassword: boolean;
    emailVerified: boolean;
}

export function Passkeys({ passkeys, hasPassword, emailVerified }: Props) {
    const supported = usePasskeySupport();

    return (
        <Card>
            <CardHeader>
                <CardTitle>Passkey</CardTitle>
                <CardDescription>
                    Masuk dengan sidik jari, wajah, atau PIN perangkat. Tidak bisa dicuri lewat halaman tiruan.
                </CardDescription>
            </CardHeader>
            <CardContent className="grid gap-4">
                {passkeys.length > 0 && (
                    <ul className="divide-y rounded-lg border">
                        {passkeys.map((passkey) => (
                            <li key={passkey.id} className="flex items-center gap-3 p-4">
                                <span className="flex size-10 shrink-0 items-center justify-center rounded-lg border bg-muted">
                                    <Fingerprint className="size-5" />
                                </span>
                                <div className="min-w-0 flex-1">
                                    <p className="text-sm font-medium break-words">{passkey.name}</p>
                                    <p className="text-sm text-muted-foreground">
                                        {passkey.last_used_at
                                            ? `Terakhir dipakai ${shortDate(passkey.last_used_at)}`
                                            : `Ditambahkan ${shortDate(passkey.created_at)}`}
                                    </p>
                                </div>
                                {hasPassword && <RemovePasskey passkey={passkey} />}
                            </li>
                        ))}
                    </ul>
                )}
                {!hasPassword || !emailVerified ? (
                    <p className="text-sm text-muted-foreground">
                        {emailVerified
                            ? 'Buat password dulu lewat “Lupa password” untuk mengelola passkey.'
                            : 'Verifikasi email dulu untuk menambahkan passkey.'}
                    </p>
                ) : supported ? (
                    <div>
                        <AddPasskey />
                    </div>
                ) : (
                    <p className="text-sm text-muted-foreground">Browser ini belum mendukung passkey.</p>
                )}
            </CardContent>
        </Card>
    );
}

/** Not an Inertia form: the password is checked first, then the device makes the key. */
function AddPasskey() {
    const [open, setOpen] = useState(false);
    const [busy, setBusy] = useState(false);
    const [errors, setErrors] = useState<{ name?: string; password?: string; passkey?: string }>({});

    const submit = async (event: SubmitEvent<HTMLFormElement>) => {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        const field = (key: string) => {
            const value = data.get(key);

            return typeof value === 'string' ? value : '';
        };
        const name = field('name').trim();
        if (!name) {
            setErrors({ name: 'Beri nama perangkat ini.' });

            return;
        }
        setBusy(true);
        setErrors({});

        try {
            const offer = await fetch('/account/passkeys/challenge', {
                method: 'POST',
                headers: {
                    Accept: 'application/json',
                    'Content-Type': 'application/json',
                    'X-XSRF-TOKEN': xsrfToken(),
                },
                body: JSON.stringify({ current_password: field('current_password') }),
            });
            if (!offer.ok) {
                setBusy(false);
                setErrors(
                    offer.status === 422
                        ? { password: (await offer.json()).errors?.current_password?.[0] }
                        : { passkey: 'Terlalu banyak percobaan. Tunggu sebentar, lalu coba lagi.' },
                );

                return;
            }
            const key = await createPasskey(await offer.json());
            router.post(
                '/account/passkeys',
                { name, ...key },
                {
                    preserveScroll: true,
                    onSuccess: () => setOpen(false),
                    onError: (failures) => setErrors({ name: failures.name, passkey: failures.passkey }),
                    onFinish: () => setBusy(false),
                },
            );
        } catch (cause) {
            setBusy(false);
            setErrors({
                passkey:
                    cause instanceof DOMException && cause.name === 'InvalidStateError'
                        ? 'Perangkat ini sudah terdaftar.'
                        : 'Passkey belum dibuat. Coba lagi.',
            });
        }
    };

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                setErrors({});
            }}
        >
            <DialogTrigger asChild>
                <Button variant="outline" size="sm">
                    Tambah passkey
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Tambah passkey</DialogTitle>
                    <DialogDescription>Browser akan meminta sidik jari, wajah, atau PIN Anda.</DialogDescription>
                </DialogHeader>
                <form noValidate onSubmit={submit} className="grid gap-4">
                    {errors.passkey && <Notice tone="danger">{errors.passkey}</Notice>}
                    <TextField
                        label="Nama perangkat"
                        name="name"
                        id="passkey_name"
                        placeholder="Misalnya: Laptop kantor"
                        maxLength={80}
                        error={errors.name}
                    />
                    <PasswordField
                        label="Password sekarang"
                        name="current_password"
                        id="passkey_current_password"
                        autoComplete="current-password"
                        error={errors.password}
                    />
                    <DialogFooter>
                        <DialogClose asChild>
                            <Button type="button" variant="ghost">
                                Batal
                            </Button>
                        </DialogClose>
                        <SubmitButton processing={busy} size="default">
                            Lanjutkan
                        </SubmitButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function RemovePasskey({ passkey }: { passkey: Passkey }) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger asChild>
                <Button variant="ghost" size="sm" className="text-destructive">
                    Hapus
                </Button>
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>Hapus passkey “{passkey.name}”?</DialogTitle>
                    <DialogDescription>Perangkat itu tidak bisa lagi dipakai untuk masuk.</DialogDescription>
                </DialogHeader>
                <Form
                    action={`/account/passkeys/${passkey.id}`}
                    method="delete"
                    noValidate
                    resetOnError
                    options={{ preserveScroll: true }}
                    onSuccess={() => setOpen(false)}
                    className="grid gap-4"
                >
                    {({ errors, processing }) => (
                        <>
                            <PasswordField
                                label="Password sekarang"
                                name="current_password"
                                id={`remove_passkey_${passkey.id}`}
                                autoComplete="current-password"
                                error={errors.current_password}
                            />
                            <DialogFooter>
                                <DialogClose asChild>
                                    <Button type="button" variant="ghost">
                                        Batal
                                    </Button>
                                </DialogClose>
                                <SubmitButton processing={processing} size="default" variant="destructive">
                                    Hapus passkey
                                </SubmitButton>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}

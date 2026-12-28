import { Form, Link, usePage } from '@inertiajs/react';

import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    state: 'register' | 'login' | 'accept' | 'wrong_account' | 'expired';
    /** Everything below is absent once the link no longer works. */
    membership?: number;
    email?: string;
    name?: string | null;
    tenant?: string;
    application?: string | null;
    signIn?: string;
}

export default function Activate({ state, membership, email, name, tenant, application, signIn }: Props) {
    // The signature is in the address, so the form posts back to it as it is.
    const { url } = usePage();

    if (state === 'expired') {
        return (
            <AuthLayout
                title="Tautan tidak berlaku"
                subtitle="Tautan ini sudah dipakai, dibatalkan, atau lewat masanya. Minta pengelola mengirim ulang undangan."
            >
                <Button asChild size="lg" className="w-full">
                    <Link href="/login">Ke halaman masuk</Link>
                </Button>
            </AuthLayout>
        );
    }

    const subtitle = `${tenant} memberi Anda akses${application ? ` ke ${application}` : ''}.`;

    return (
        <AuthLayout title="Aktifkan akun" subtitle={subtitle}>
            {state === 'register' && (
                <Form action={url} method="post" noValidate className="grid gap-5">
                    {({ errors, processing }) => (
                        <>
                            <TextField
                                label="Email"
                                name="email"
                                type="email"
                                autoComplete="username"
                                defaultValue={email}
                                readOnly
                            />
                            <TextField
                                label="Nama"
                                name="name"
                                autoComplete="name"
                                defaultValue={name ?? ''}
                                error={errors.name}
                            />
                            <PasswordField
                                label="Password"
                                name="password"
                                autoComplete="new-password"
                                autoFocus
                                hint="Minimal 8 karakter."
                                error={errors.password}
                            />
                            <PasswordField
                                label="Ulangi password"
                                name="password_confirmation"
                                autoComplete="new-password"
                            />
                            <SubmitButton processing={processing}>Aktifkan akun</SubmitButton>
                        </>
                    )}
                </Form>
            )}

            {state === 'login' && (
                <div className="grid gap-4">
                    <p className="text-sm">
                        Anda sudah punya akun untuk <strong className="break-all">{email}</strong>. Masuk dulu untuk
                        menerima undangan.
                    </p>
                    <Button asChild size="lg">
                        <Link href={signIn!}>Masuk</Link>
                    </Button>
                </div>
            )}

            {state === 'accept' && (
                <Button asChild size="lg" className="w-full">
                    <Link href={`/invitations/${membership}`} method="put" as="button">
                        Terima undangan
                    </Link>
                </Button>
            )}

            {state === 'wrong_account' && (
                <div className="grid gap-4">
                    <p className="text-sm">
                        Undangan ini untuk <strong className="break-all">{email}</strong>, sedangkan Anda masuk dengan
                        akun lain. Keluar, lalu buka tautannya lagi.
                    </p>
                    <Button asChild size="lg" variant="outline">
                        <Link href="/logout" method="post" as="button">
                            Keluar
                        </Link>
                    </Button>
                </div>
            )}
        </AuthLayout>
    );
}

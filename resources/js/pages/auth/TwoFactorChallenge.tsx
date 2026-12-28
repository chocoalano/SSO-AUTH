import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';

import { SubmitButton, TextField } from '@/components/fields';
import { linkClass } from '@/components/text-link';
import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';

export default function TwoFactorChallenge() {
    const [recovery, setRecovery] = useState(false);

    return (
        <AuthLayout
            title="Verifikasi dua langkah"
            subtitle={recovery ? 'Masukkan salah satu kode cadangan Anda.' : 'Buka aplikasi authenticator Anda.'}
            footer={
                <Link href="/login" className={linkClass}>
                    Masuk ulang
                </Link>
            }
        >
            <Form action="/login/code" method="post" noValidate resetOnError className="grid gap-5">
                {({ errors, processing }) => (
                    <>
                        <TextField
                            key={recovery ? 'recovery' : 'authenticator'}
                            label={recovery ? 'Kode cadangan' : 'Kode 6 angka'}
                            name="code"
                            inputMode={recovery ? 'text' : 'numeric'}
                            autoComplete={recovery ? 'off' : 'one-time-code'}
                            autoFocus
                            error={errors.code}
                        />
                        <SubmitButton processing={processing}>Verifikasi</SubmitButton>
                    </>
                )}
            </Form>

            <Button
                type="button"
                variant="link"
                className="mt-4 w-full text-foreground"
                onClick={() => setRecovery(!recovery)}
            >
                {recovery ? 'Pakai aplikasi authenticator' : 'Pakai kode cadangan'}
            </Button>
        </AuthLayout>
    );
}

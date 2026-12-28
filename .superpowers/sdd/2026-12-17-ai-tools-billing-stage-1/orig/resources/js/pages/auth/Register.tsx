import { Form, Link, usePage } from '@inertiajs/react';

import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import type { Choice } from '@/components/social';
import { SocialButtons } from '@/components/social';
import { linkClass } from '@/components/text-link';
import AuthLayout from '@/layouts/AuthLayout';
import { useAppName } from '@/hooks/use-app-name';

export default function Register({ providers }: { providers: Choice[] }) {
    const appName = useAppName();
    const { errors } = usePage().props;

    return (
        <AuthLayout
            title={`Buat akun ${appName}`}
            subtitle={`Satu akun untuk semua aplikasi ${appName}.`}
            footer={
                <>
                    Sudah punya akun?{' '}
                    <Link href="/login" className={linkClass}>
                        Masuk
                    </Link>
                </>
            }
        >
            <Form
                action="/register"
                method="post"
                noValidate
                resetOnError={['password', 'password_confirmation']}
                className="grid gap-5"
            >
                {({ errors, processing }) => (
                    <>
                        <TextField label="Nama" name="name" autoComplete="name" autoFocus error={errors.name} />
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="username"
                            error={errors.email}
                        />
                        <PasswordField
                            label="Password"
                            name="password"
                            autoComplete="new-password"
                            hint="Minimal 8 karakter."
                            error={errors.password}
                        />
                        <PasswordField
                            label="Ulangi password"
                            name="password_confirmation"
                            autoComplete="new-password"
                        />
                        <SubmitButton processing={processing}>Daftar</SubmitButton>
                    </>
                )}
            </Form>

            <SocialButtons providers={providers} error={errors.social} />
        </AuthLayout>
    );
}

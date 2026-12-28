import { Form, Link, usePage } from '@inertiajs/react';

import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import { PasskeySignIn } from '@/components/passkey-sign-in';
import type { Choice } from '@/components/social';
import { SocialButtons } from '@/components/social';
import { linkClass } from '@/components/text-link';
import { Checkbox } from '@/components/ui/checkbox';
import { Label } from '@/components/ui/label';
import AuthLayout from '@/layouts/AuthLayout';
import { useAppName } from '@/hooks/use-app-name';

export default function Login({ providers }: { providers: Choice[] }) {
    const appName = useAppName();
    const { errors } = usePage().props;

    return (
        <AuthLayout
            title={`Masuk ke ${appName}`}
            subtitle={`Satu akun untuk semua aplikasi ${appName}.`}
            footer={
                <>
                    Belum punya akun?{' '}
                    <Link href="/register" className={linkClass}>
                        Daftar
                    </Link>
                </>
            }
        >
            <Form action="/login" method="post" noValidate resetOnError={['password']} className="grid gap-5">
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="username"
                            autoFocus
                            error={errors.email}
                        />
                        <PasswordField
                            label="Password"
                            name="password"
                            autoComplete="current-password"
                            error={errors.password}
                        />
                        <div className="flex items-center justify-between text-sm">
                            <div className="flex items-center gap-2">
                                <Checkbox id="remember" name="remember" />
                                <Label htmlFor="remember" className="font-normal">
                                    Ingat saya
                                </Label>
                            </div>
                            <Link href="/forgot-password" className={linkClass}>
                                Lupa password?
                            </Link>
                        </div>
                        <SubmitButton processing={processing}>Masuk</SubmitButton>
                    </>
                )}
            </Form>

            <PasskeySignIn error={errors.passkey} />
            <SocialButtons providers={providers} error={errors.social} />
        </AuthLayout>
    );
}

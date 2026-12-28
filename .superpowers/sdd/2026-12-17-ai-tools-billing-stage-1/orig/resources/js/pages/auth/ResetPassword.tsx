import { Form } from '@inertiajs/react';

import { PasswordField, SubmitButton, TextField } from '@/components/fields';
import AuthLayout from '@/layouts/AuthLayout';

export default function ResetPassword({ token, email }: { token: string; email: string }) {
    return (
        <AuthLayout title="Password baru">
            <Form
                action="/reset-password"
                method="post"
                noValidate
                transform={(data) => ({ ...data, token })}
                className="grid gap-5"
            >
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="username"
                            defaultValue={email}
                            readOnly
                            error={errors.email}
                        />
                        <PasswordField
                            label="Password baru"
                            name="password"
                            autoComplete="new-password"
                            autoFocus
                            hint="Minimal 8 karakter."
                            error={errors.password}
                        />
                        <PasswordField
                            label="Ulangi password baru"
                            name="password_confirmation"
                            autoComplete="new-password"
                        />
                        <SubmitButton processing={processing}>Simpan password</SubmitButton>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

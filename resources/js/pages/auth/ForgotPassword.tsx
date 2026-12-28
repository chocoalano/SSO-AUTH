import { Form, Link } from '@inertiajs/react';

import { SubmitButton, TextField } from '@/components/fields';
import { linkClass } from '@/components/text-link';
import AuthLayout from '@/layouts/AuthLayout';

export default function ForgotPassword() {
    return (
        <AuthLayout
            title="Lupa password"
            subtitle="Kami kirim tautan untuk membuat password baru."
            footer={
                <Link href="/login" className={linkClass}>
                    Kembali ke halaman masuk
                </Link>
            }
        >
            <Form action="/forgot-password" method="post" noValidate className="grid gap-5">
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
                        <SubmitButton processing={processing}>Kirim tautan</SubmitButton>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

import { Form, Link } from '@inertiajs/react';

import { SubmitButton, TextField } from '@/components/fields';
import { linkClass } from '@/components/text-link';
import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    provider: string;
    name: string | null;
    email: string | null;
}

export default function CompleteRegistration({ provider, name, email }: Props) {
    return (
        <AuthLayout
            title="Satu langkah lagi"
            subtitle={`Kami perlu memastikan email Anda. ${provider} tidak menjaminnya.`}
            footer={
                <>
                    Sudah punya akun?{' '}
                    <Link href="/login" className={linkClass}>
                        Masuk, lalu hubungkan {provider}
                    </Link>
                </>
            }
        >
            <Form action="/auth/complete" method="post" noValidate className="grid gap-5">
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Nama"
                            name="name"
                            defaultValue={name ?? ''}
                            autoComplete="name"
                            error={errors.name}
                        />
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            defaultValue={email ?? ''}
                            autoComplete="email"
                            error={errors.email}
                        />
                        <SubmitButton processing={processing}>Kirim tautan verifikasi</SubmitButton>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

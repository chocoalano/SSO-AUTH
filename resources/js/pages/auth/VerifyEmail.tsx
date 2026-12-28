import { Form, Link } from '@inertiajs/react';
import { MailCheck } from 'lucide-react';

import { SubmitButton } from '@/components/fields';
import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';

export default function VerifyEmail({ email }: { email: string }) {
    return (
        <AuthLayout
            title="Verifikasi email"
            subtitle={
                <>
                    Buka tautan yang kami kirim ke <strong className="text-foreground">{email}</strong> untuk
                    melanjutkan.
                </>
            }
            footer={
                <Button asChild variant="link" className="h-auto p-0 text-foreground underline">
                    <Link href="/logout" method="post" as="button">
                        Keluar
                    </Link>
                </Button>
            }
        >
            <div className="mb-6 flex items-center gap-4 rounded-xl border bg-muted p-4 text-sm">
                <MailCheck className="size-8 shrink-0" />
                <p>Belum ada di kotak masuk? Periksa folder spam, atau minta tautan baru.</p>
            </div>
            <Form action="/verify-email" method="post" className="grid">
                {({ processing }) => <SubmitButton processing={processing}>Kirim ulang tautan</SubmitButton>}
            </Form>
        </AuthLayout>
    );
}

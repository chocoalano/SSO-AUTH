import { Link } from '@inertiajs/react';

import { Button } from '@/components/ui/button';
import AuthLayout from '@/layouts/AuthLayout';

export default function InvalidApplication() {
    return (
        <AuthLayout
            title="Permintaan masuk tidak valid"
            subtitle="Aplikasi ini belum terdaftar, atau alamat kembalinya tidak cocok."
        >
            <p className="text-sm text-muted-foreground">
                Buka ulang aplikasi yang Anda tuju. Jika tetap gagal, hubungi administrator.
            </p>
            <Button asChild className="mt-5">
                <Link href="/account">Ke akun saya</Link>
            </Button>
        </AuthLayout>
    );
}

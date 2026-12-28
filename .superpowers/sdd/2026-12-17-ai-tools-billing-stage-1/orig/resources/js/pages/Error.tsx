import { Head, Link } from '@inertiajs/react';

import { Logo } from '@/components/brand';
import { ThemeToggle } from '@/components/theme';
import { Button } from '@/components/ui/button';
import { Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle } from '@/components/ui/empty';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

const explanations: Record<number, [string, string]> = {
    403: ['Anda tidak punya akses', 'Minta pemilik atau admin tenant memberi Anda akses.'],
    404: ['Halaman tidak ditemukan', 'Alamatnya salah, atau halaman ini sudah dipindahkan.'],
    419: ['Halaman kedaluwarsa', 'Muat ulang halaman, lalu coba lagi.'],
    429: ['Terlalu banyak percobaan', 'Tunggu sebentar sebelum mencoba lagi.'],
    500: ['Ada yang salah di sisi kami', 'Coba lagi sebentar. Jika tetap gagal, hubungi administrator.'],
    503: ['Sedang dalam perawatan', 'Kami akan kembali sebentar lagi.'],
};

export default function Error({ error }: Props) {
    const appName = useAppName();
    const [title, description] = explanations[error.status] ?? ['Terjadi kesalahan', error.message];

    return (
        <main className="relative flex min-h-svh flex-col items-center justify-center px-6">
            <Head title={`${title} · ${appName}`} />
            <ThemeToggle className="absolute top-3 right-3" />
            <Logo />
            <Empty className="flex-none">
                <EmptyHeader>
                    <p className="text-6xl font-semibold tracking-tight">{error.status}</p>
                    <EmptyTitle className="text-xl">{title}</EmptyTitle>
                    <EmptyDescription>{description}</EmptyDescription>
                </EmptyHeader>
                <EmptyContent>
                    <Button asChild>
                        <Link href="/">Ke halaman depan</Link>
                    </Button>
                </EmptyContent>
            </Empty>
        </main>
    );
}

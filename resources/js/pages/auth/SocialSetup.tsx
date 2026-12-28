import { Link } from '@inertiajs/react';
import { ExternalLink } from 'lucide-react';

import { Notice } from '@/components/notice';
import { linkClass } from '@/components/text-link';
import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    setup: {
        label: string;
        variables: string[];
        callbackUrl: string;
        consoleUrl: string;
        note: string | null;
    };
}

const code = 'mt-2 block overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs whitespace-pre';

export default function SocialSetup({ setup }: Props) {
    // The session cookie belongs to one address; a callback to another one arrives without it.
    const elsewhere =
        typeof window !== 'undefined' && new URL(setup.callbackUrl).origin !== window.location.origin
            ? new URL(setup.callbackUrl).origin
            : null;

    return (
        <AuthLayout
            title={`${setup.label} belum diatur`}
            subtitle="Halaman ini hanya muncul di luar production."
            footer={
                <Link href="/login" className={linkClass}>
                    Kembali ke halaman masuk
                </Link>
            }
        >
            {setup.note && (
                <Notice tone="warning" className="mb-5">
                    {setup.note}
                </Notice>
            )}

            <ol className="list-decimal space-y-5 pl-5 text-sm">
                <li>
                    Buat aplikasi di{' '}
                    <a href={setup.consoleUrl} target="_blank" rel="noreferrer" className={linkClass}>
                        konsol developer {setup.label} <ExternalLink className="inline size-3.5" />
                    </a>
                </li>
                <li>
                    Daftarkan alamat callback ini, persis:
                    <code className={code}>{setup.callbackUrl}</code>
                </li>
                <li>
                    Tambahkan ke berkas <strong>.env</strong> beserta nilainya:
                    <code className={code}>{setup.variables.map((variable) => `${variable}=`).join('\n')}</code>
                </li>
                <li>
                    Simpan. Server dev memuat ulang sendiri; selain itu, jalankan ulang server. Lalu kembali ke halaman
                    masuk.
                </li>
            </ol>

            {elsewhere && (
                <Notice tone="danger" className="mt-5">
                    Anda membuka situs ini dari alamat lain. Buka lewat <strong>{elsewhere}</strong>, atau ubah APP_URL
                    di .env, supaya login bisa selesai.
                </Notice>
            )}
        </AuthLayout>
    );
}

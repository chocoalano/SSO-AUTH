import { Head, Link, usePage } from '@inertiajs/react';
import { Database, History, KeyRound, ShieldCheck } from 'lucide-react';
import type { ReactNode } from 'react';

import { Illustration, Logo } from '@/components/brand';
import { Notice } from '@/components/notice';
import { ThemeToggle } from '@/components/theme';
import { useAppName } from '@/hooks/use-app-name';

interface Props {
    title: string;
    subtitle?: ReactNode;
    children: ReactNode;
    footer?: ReactNode;
}

const assurancesFor = (appName: string) =>
    [
        [Database, 'Database sendiri untuk tiap tenant', 'Data perusahaan Anda tidak bercampur dengan yang lain.'],
        [
            KeyRound,
            'Sekali masuk dengan OAuth 2.0 + PKCE',
            `Password hanya diketik di ${appName}, tidak di tiap aplikasi.`,
        ],
        [
            ShieldCheck,
            'Akses bisa diputus cepat',
            'Akun yang ditangguhkan keluar dari semua aplikasi dalam satu menit.',
        ],
        [History, 'Setiap perubahan tercatat', 'Jejak audit menyimpan siapa mengubah apa.'],
    ] as const;

export default function AuthLayout({ title, subtitle, children, footer }: Props) {
    const appName = useAppName();
    const { status } = usePage<{ status?: string | null }>().props;

    return (
        <div className="relative grid min-h-svh lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
            <Head title={`${title} · ${appName}`} />
            <ThemeToggle className="absolute top-3 right-3" />

            <aside className="hidden flex-col justify-between border-r bg-muted p-12 lg:flex dark:bg-card">
                <Link href="/" aria-label={`${appName}, ke halaman depan`}>
                    <Logo />
                </Link>

                <div className="max-w-md">
                    {/* Only where the window is tall enough to still show the rest. */}
                    <Illustration className="mb-6 -ml-4 hidden size-56 [@media(min-height:54rem)]:block" />
                    <p className="text-4xl leading-tight font-semibold tracking-tight">
                        Satu akun untuk seluruh perusahaan
                    </p>
                    <ul className="mt-10 space-y-6">
                        {assurancesFor(appName).map(([Icon, heading, body]) => (
                            <li key={heading} className="flex gap-4">
                                <span className="flex size-10 shrink-0 items-center justify-center rounded-lg border bg-background">
                                    <Icon className="size-5" />
                                </span>
                                <span>
                                    <span className="block font-medium">{heading}</span>
                                    <span className="block text-sm text-muted-foreground">{body}</span>
                                </span>
                            </li>
                        ))}
                    </ul>
                </div>

                <p className="text-sm text-muted-foreground">{appName} Enterprise Application Ecosystem</p>
            </aside>

            <div className="flex flex-col items-center justify-center px-4 py-10 sm:px-8">
                <main className="w-full max-w-sm">
                    <Link href="/" aria-label={`${appName}, ke halaman depan`} className="mb-8 inline-block lg:hidden">
                        <Logo />
                    </Link>
                    <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                    {subtitle && <p className="mt-1.5 text-sm text-muted-foreground">{subtitle}</p>}

                    {status && (
                        <Notice tone="success" className="mt-5">
                            {status}
                        </Notice>
                    )}

                    <div className="mt-7">{children}</div>
                </main>

                {footer && <p className="mt-8 text-sm text-muted-foreground">{footer}</p>}
            </div>
        </div>
    );
}

import { Head, Link } from '@inertiajs/react';

import { Logo } from '@/components/brand';
import { date } from '@/components/console/money';
import { ThemeToggle } from '@/components/theme';
import { useAppName } from '@/hooks/use-app-name';

export default function Terms({ body, since }: { body: string; since: string }) {
    const appName = useAppName();

    return (
        <div className="min-h-svh">
            <Head title={`Syarat Panda Panel · ${appName}`} />
            <header className="border-b px-4 md:px-6">
                <div className="mx-auto flex h-16 max-w-3xl items-center justify-between">
                    <Link href="/" aria-label={`${appName}, ke halaman depan`}>
                        <Logo />
                    </Link>
                    <ThemeToggle />
                </div>
            </header>
            <main className="mx-auto max-w-3xl px-4 py-10 md:px-6">
                <h1 className="text-3xl font-semibold tracking-tight">Syarat dan ketentuan Panda Panel</h1>
                <p className="mt-2 text-sm text-muted-foreground">Versi {date(since)}.</p>
                {/* Written by us, not by visitors: see resources/views/panda/terms.html. */}
                <div
                    className="mt-8 text-sm leading-relaxed [&_h2]:mt-8 [&_h2]:text-lg [&_h2]:font-semibold [&_li]:mt-2 [&_p]:mt-3 [&_table]:mt-4 [&_table]:w-full [&_table]:max-w-sm [&_td]:border-b [&_td]:py-2 [&_td]:tabular-nums [&_th]:border-b [&_th]:py-2 [&_th]:text-left [&_th]:font-medium [&_ul]:mt-3 [&_ul]:list-disc [&_ul]:pl-5"
                    dangerouslySetInnerHTML={{ __html: body }}
                />
            </main>
        </div>
    );
}

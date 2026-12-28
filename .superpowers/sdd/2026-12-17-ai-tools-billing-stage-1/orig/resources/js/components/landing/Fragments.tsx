import { Check } from 'lucide-react';
import type { ReactNode } from 'react';

import { AppTile } from '@/components/console/app-tile';
import { StatusBadge } from '@/components/status-badge';
import { useAppName } from '@/hooks/use-app-name';

/* Small pieces of the product, drawn with sample data to show how a feature behaves. */

const panel = 'rounded-xl border bg-card/60 p-5 text-sm';

export function SignOnFragment() {
    return (
        <div className={panel}>
            <p className="text-muted-foreground">Masuk sebagai budi@example.com</p>
            <ul className="mt-4 grid gap-2">
                {['HRMS', 'FATMS', 'POS'].map((code) => (
                    <li key={code} className="flex items-center gap-3 rounded-lg border p-2.5">
                        <AppTile code={code} className="size-8" />
                        <span className="flex-1 font-medium">{code}</span>
                        <span className="flex items-center gap-1 text-muted-foreground">
                            <Check className="size-4 text-emerald-600 dark:text-emerald-500" /> Tanpa password lagi
                        </span>
                    </li>
                ))}
            </ul>
        </div>
    );
}

export function RevokeFragment() {
    const appName = useAppName();

    return (
        <div className="grid pt-2 text-sm">
            <div className="mx-8 rounded-t-xl border border-b-0 bg-card/30 px-4 py-2 text-muted-foreground">Aktif</div>
            <div className="mx-4 rounded-t-xl border border-b-0 bg-card/60 px-4 py-2 text-muted-foreground">
                Akun ditangguhkan
            </div>
            <div className="rounded-xl border bg-card p-5">
                <StatusBadge tone="danger">Akses diputus</StatusBadge>
                <p className="mt-3">Semua aplikasi yang tersambung menolak akun ini dalam satu menit.</p>
                <p className="mt-3 text-muted-foreground">Berlaku juga saat keluar dari {appName}.</p>
            </div>
        </div>
    );
}

export function AuditFragment() {
    return (
        <div className={panel}>
            <ul className="divide-y">
                {[
                    ['Mengundang anggota', 'dewi@example.com'],
                    ['Mengubah peran anggota', 'budi@example.com'],
                    ['Menambah cabang', 'Cabang Surabaya'],
                    ['Mengaktifkan aplikasi', 'HRMS'],
                ].map(([what, target]) => (
                    <li key={what} className="flex flex-wrap justify-between gap-x-4 py-2.5 first:pt-0 last:pb-0">
                        <span className="font-medium">{what}</span>
                        <span className="text-muted-foreground">{target}</span>
                    </li>
                ))}
            </ul>
        </div>
    );
}

export function TenantFragment() {
    return (
        <div className={`${panel} font-mono text-xs leading-7`}>
            {[
                ['PT Maju Jaya', 'database sendiri'],
                ['CV Sinar Abadi', 'database sendiri'],
                ['Grup Nusantara', 'database sendiri'],
            ].map(([tenant, store]) => (
                <p key={tenant} className="flex flex-wrap justify-between gap-x-4 border-b py-1.5 last:border-0">
                    <span>{tenant}</span>
                    <span className="text-muted-foreground">→ {store}</span>
                </p>
            ))}
        </div>
    );
}

export function Column({ title, body, children }: { title: string; body: string; children: ReactNode }) {
    return (
        <div data-reveal className="py-10 lg:px-10 lg:first:pl-0 lg:last:pr-0">
            <h3 className="text-xl font-medium">{title}</h3>
            <p className="mt-2 mb-8 text-muted-foreground">{body}</p>
            {children}
        </div>
    );
}

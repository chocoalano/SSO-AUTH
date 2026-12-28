import { Plus } from 'lucide-react';
import type { ReactNode } from 'react';

import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { useAppName } from '@/hooks/use-app-name';

/** Line drawings: sheets for many apps behind one sign-in, stacked stores, a guarded node. */
const art: Record<string, ReactNode> = {
    akun: [0, 1, 2, 3].map((n) => (
        <path key={n} d={`M${40 + n * 38} ${96 - n * 10} l86 -38 v122 l-86 38 Z`} opacity={0.25 + n * 0.22} />
    )),
    data: [0, 1, 2, 3].map((n) => (
        <g key={n} transform={`translate(0 ${n * 30})`} opacity={1 - n * 0.2}>
            <ellipse cx="140" cy="62" rx="78" ry="24" />
            <path d="M62 62 v18 a78 24 0 0 0 156 0 v-18" />
        </g>
    )),
    akses: (
        <>
            {[-60, 0, 60].map((n) => (
                <g key={n} opacity="0.35" strokeDasharray="4 5">
                    <path d={`M0 ${60 + n} L280 ${200 + n}`} />
                    <path d={`M0 ${200 + n} L280 ${60 + n}`} />
                </g>
            ))}
            <path d="M140 88 l56 28 -56 28 -56 -28 Z" />
            <path d="M84 116 v20 l56 28 56 -28 v-20" />
            <path d="M126 114 v-16 a14 14 0 0 1 28 0 v16" />
        </>
    ),
};

const pillarsFor = (appName: string) => [
    {
        key: 'akun',
        title: 'Satu akun, sekali masuk',
        points: [
            'Setelah masuk di satu aplikasi, aplikasi berikutnya terbuka tanpa mengetik ulang.',
            'Aplikasi menerima token berumur pendek, bukan password Anda.',
            `Keluar dari ${appName}, aplikasi yang tersambung ikut keluar dalam satu menit.`,
        ],
    },
    {
        key: 'data',
        title: 'Database untuk tiap tenant',
        points: [
            'Setiap grup usaha mendapat database sendiri dengan hak akses terpisah.',
            'Satu tenant bisa memuat beberapa perusahaan dan cabang.',
            'Menonaktifkan aplikasi tidak menghapus datanya.',
        ],
    },
    {
        key: 'akses',
        title: 'Akses yang terkendali',
        points: [
            'Peran pemilik, admin, dan anggota menentukan siapa boleh mengubah apa.',
            'Akun yang ditangguhkan kehilangan akses ke semua aplikasi dalam satu menit.',
            'Setiap perubahan tercatat di jejak audit yang tidak bisa disunting.',
        ],
    },
];

export default function Pillars() {
    const pillars = pillarsFor(useAppName());

    return (
        <ul className="mt-14 grid gap-3 lg:grid-cols-3">
            {pillars.map((pillar) => (
                <li key={pillar.key} data-reveal className="overflow-hidden rounded-3xl border bg-card/60">
                    <svg
                        viewBox="0 0 280 240"
                        aria-hidden="true"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1"
                        className="h-64 w-full text-muted-foreground [mask-image:linear-gradient(to_bottom,black_60%,transparent)]"
                    >
                        {art[pillar.key]}
                    </svg>
                    <div className="flex items-center justify-between gap-4 p-6">
                        <h3 className="text-lg font-medium">{pillar.title}</h3>
                        <Dialog>
                            <DialogTrigger asChild>
                                <Button
                                    variant="outline"
                                    size="icon"
                                    aria-label={`Rincian: ${pillar.title}`}
                                    className="shrink-0 rounded-full"
                                >
                                    <Plus />
                                </Button>
                            </DialogTrigger>
                            <DialogContent>
                                <DialogHeader>
                                    <DialogTitle>{pillar.title}</DialogTitle>
                                    <DialogDescription>Sudah berjalan di console dan SSO.</DialogDescription>
                                </DialogHeader>
                                <ul className="grid gap-3 text-sm">
                                    {pillar.points.map((point) => (
                                        <li key={point} className="border-l-2 pl-3">
                                            {point}
                                        </li>
                                    ))}
                                </ul>
                            </DialogContent>
                        </Dialog>
                    </div>
                </li>
            ))}
        </ul>
    );
}

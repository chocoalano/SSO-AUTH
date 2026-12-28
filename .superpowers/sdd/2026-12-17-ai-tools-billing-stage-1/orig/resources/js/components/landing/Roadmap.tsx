import { ChevronLeft, ChevronRight } from 'lucide-react';
import { useRef } from 'react';

import { StatusBadge } from '@/components/status-badge';
import { Button } from '@/components/ui/button';

const stages = [
    { when: 'Tersedia', what: 'Akun & sekali masuk', note: 'Login, verifikasi email, dan OAuth 2.0 untuk aplikasi.' },
    { when: 'Tersedia', what: 'Console', note: 'Tenant, perusahaan, anggota, aktivasi aplikasi, dan jejak audit.' },
    { when: 'Berikutnya', what: 'HRMS', note: 'Karyawan, absensi, cuti, dan penggajian.' },
    { when: 'Direncanakan', what: 'FATMS', note: 'Pembukuan yang menjadi dasar aplikasi lain.' },
    { when: 'Direncanakan', what: 'GAMS, ITMS, MTCMS', note: 'Layanan umum, IT, dan perawatan.' },
    { when: 'Direncanakan', what: 'ERP, INVMS', note: 'Pembelian, produksi, dan stok.' },
    { when: 'Direncanakan', what: 'CRM, POS', note: 'Pelanggan dan kasir.' },
];

const tones = { Tersedia: 'success', Berikutnya: 'warning', Direncanakan: 'neutral' } as const;

export default function Roadmap() {
    const track = useRef<HTMLOListElement>(null);
    const move = (direction: number) => track.current?.scrollBy({ left: direction * 320, behavior: 'smooth' });

    return (
        <>
            <ol ref={track} className="mt-12 flex snap-x gap-4 overflow-x-auto pb-2 [scrollbar-width:none]">
                {stages.map((stage) => (
                    <li
                        key={stage.what}
                        className="flex w-72 shrink-0 snap-start flex-col justify-between gap-16 rounded-2xl border bg-card/60 p-6"
                    >
                        <StatusBadge tone={tones[stage.when as keyof typeof tones]}>{stage.when}</StatusBadge>
                        <div>
                            <h3 className="font-medium">{stage.what}</h3>
                            <p className="mt-1 text-sm text-muted-foreground">{stage.note}</p>
                        </div>
                    </li>
                ))}
            </ol>
            <div className="mt-6 flex justify-center gap-2">
                <Button
                    variant="outline"
                    size="icon-lg"
                    className="rounded-full"
                    aria-label="Geser ke kiri"
                    onClick={() => move(-1)}
                >
                    <ChevronLeft />
                </Button>
                <Button
                    variant="outline"
                    size="icon-lg"
                    className="rounded-full"
                    aria-label="Geser ke kanan"
                    onClick={() => move(1)}
                >
                    <ChevronRight />
                </Button>
            </div>
        </>
    );
}

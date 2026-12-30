import { Building2, Grid2x2, History, LayoutDashboard, Receipt, Users } from 'lucide-react';

import { AppIcon } from '@/components/brand';
import { AppTile } from '@/components/console/app-tile';
import { StatusBadge } from '@/components/status-badge';
import { useAppName } from '@/hooks/use-app-name';

const menu = [
    [
        'Platform',
        [
            [LayoutDashboard, 'Ringkasan'],
            [Grid2x2, 'Aplikasi'],
        ],
    ],
    [
        'Organisasi',
        [
            [Building2, 'Perusahaan'],
            [Users, 'Anggota'],
        ],
    ],
    [
        'Administrasi',
        [
            [Receipt, 'Tagihan'],
            [History, 'Jejak audit'],
        ],
    ],
] as const;

const apps = [
    ['HRMS', 'SDM & kehadiran'],
    ['FATMS', 'Keuangan & akuntansi'],
    ['GAMS', 'Umum & fasilitas'],
    ['INVMS', 'Gudang & stok'],
    ['POS', 'Kasir & toko'],
];

const changes = [
    ['Mengaktifkan aplikasi', 'HRMS, FATMS, GAMS', 'Sari Wijaya'],
    ['Menambah perusahaan', 'PT Maju Jaya Logistik', 'Sari Wijaya'],
    ['Menerima undangan', 'budi@example.com', 'Budi Santoso'],
    ['Mengubah peran anggota', 'budi@example.com', 'Sari Wijaya'],
    ['Menambah cabang', 'Cabang Surabaya', 'Budi Santoso'],
];

const delay = (index: number) => ({ animationDelay: `${600 + index * 110}ms` });

/** The console laid back at an angle. A drawing with sample data, not a screenshot. */
export default function HeroStage() {
    const appName = useAppName();

    return (
        <div className="relative h-80 overflow-hidden mask-[linear-gradient(to_bottom,black_50%,transparent)] sm:h-120 lg:h-152">
            <p className="sr-only">Ilustrasi console {appName}: menu tenant, daftar aplikasi, dan aktivitas terbaru.</p>
            <div
                aria-hidden
                className="absolute top-20 left-1/2 w-6xl -translate-x-1/2 origin-top max-lg:top-24 max-lg:scale-[0.7] max-sm:top-16 max-sm:left-[74%] max-sm:scale-[0.55]"
            >
                <div className="rise [animation-delay:350ms]">
                    <div className="grid grid-cols-[14rem_20rem_1fr] overflow-hidden rounded-xl border bg-card text-sm shadow-2xl transform-[perspective(2400px)_rotateX(34deg)_rotateZ(-11deg)_skewX(6deg)]">
                        <div className="border-r p-4">
                            <p className="flex items-center gap-2 font-semibold">
                                <AppIcon className="size-5" /> PT Maju Jaya
                            </p>
                            {menu.map(([group, items]) => (
                                <div key={group} className="mt-5">
                                    <p className="text-xs text-muted-foreground">{group}</p>
                                    {items.map(([Icon, label]) => (
                                        <p
                                            key={label}
                                            className={`mt-1 flex items-center gap-2 rounded-md px-2 py-1.5 ${label === 'Ringkasan' ? 'bg-accent' : 'text-muted-foreground'}`}
                                        >
                                            <Icon className="size-4" /> {label}
                                        </p>
                                    ))}
                                </div>
                            ))}
                        </div>
                        <div className="border-r">
                            <p className="border-b px-4 py-3 font-medium">Aplikasi Anda</p>
                            {apps.map(([code, area], index) => (
                                <div
                                    key={code}
                                    className="rise flex items-center gap-3 border-b px-4 py-3"
                                    style={delay(index)}
                                >
                                    <AppTile code={code} />
                                    <span>
                                        <span className="block font-medium">{code}</span>
                                        <span className="block text-muted-foreground">{area}</span>
                                    </span>
                                </div>
                            ))}
                        </div>
                        <div>
                            <div className="flex items-center justify-between border-b px-5 py-3">
                                <p className="font-medium">Aktivitas terbaru</p>
                                <StatusBadge tone="success">Database aktif</StatusBadge>
                            </div>
                            {changes.map(([what, target, who], index) => (
                                <div key={what} className="rise border-b px-5 py-4" style={delay(index + 2)}>
                                    <p className="font-medium">
                                        {what} <span className="font-normal text-muted-foreground">· {target}</span>
                                    </p>
                                    <p className="text-muted-foreground">oleh {who}</p>
                                </div>
                            ))}
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}

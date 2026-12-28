import { Grid2x2, History, LayoutDashboard, Users } from 'lucide-react';

import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useAppName } from '@/hooks/use-app-name';

import membersDark from '../../../images/landing/anggota-dark.webp';
import members from '../../../images/landing/anggota.webp';
import appsDark from '../../../images/landing/aplikasi-dark.webp';
import apps from '../../../images/landing/aplikasi.webp';
import auditDark from '../../../images/landing/audit-dark.webp';
import audit from '../../../images/landing/audit.webp';
import overviewDark from '../../../images/landing/ringkasan-dark.webp';
import overview from '../../../images/landing/ringkasan.webp';
import BrowserFrame from './BrowserFrame';

const screens = [
    {
        key: 'ringkasan',
        label: 'Ringkasan',
        icon: LayoutDashboard,
        image: overview,
        dark: overviewDark,
        note: 'Aktivitas, hal yang perlu perhatian, dan cakupan aplikasi dalam satu layar.',
    },
    {
        key: 'aplikasi',
        label: 'Aplikasi',
        icon: Grid2x2,
        image: apps,
        dark: appsDark,
        note: 'Aktifkan yang dibutuhkan. Prasyaratnya ditunjukkan sebelum Anda setuju.',
    },
    {
        key: 'anggota',
        label: 'Anggota',
        icon: Users,
        image: members,
        dark: membersDark,
        note: 'Undang lewat email, atur peran, tangguhkan atau cabut kapan saja.',
    },
    {
        key: 'audit',
        label: 'Jejak audit',
        icon: History,
        image: audit,
        dark: auditDark,
        note: 'Siapa mengubah apa, tersimpan dan tidak bisa disunting.',
    },
];

export default function Showcase() {
    const appName = useAppName();

    return (
        <Tabs defaultValue="ringkasan" className="mt-12 items-center gap-6">
            <TabsList className="h-auto! max-w-full flex-wrap">
                {screens.map((screen) => (
                    <TabsTrigger key={screen.key} value={screen.key} className="h-8 flex-none px-3">
                        <screen.icon /> {screen.label}
                    </TabsTrigger>
                ))}
            </TabsList>
            {screens.map((screen) => (
                <TabsContent key={screen.key} value={screen.key} className="mx-auto w-full max-w-5xl">
                    <p className="mb-5 text-center text-muted-foreground">{screen.note}</p>
                    <BrowserFrame
                        src={screen.image}
                        darkSrc={screen.dark}
                        address={`console ${appName} · ${screen.label}`}
                        alt={`Halaman ${screen.label} di console ${appName}, berisi data contoh`}
                    />
                </TabsContent>
            ))}
        </Tabs>
    );
}

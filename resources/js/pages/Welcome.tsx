import { Head, Link } from '@inertiajs/react';
import { ArrowRight, Ban, ChevronRight, Database, History, KeyRound, MailCheck, UserCog } from 'lucide-react';

import { Illustration, Logo } from '@/components/brand';
import { AppTile } from '@/components/console/app-tile';
import AppPicker from '@/components/landing/AppPicker';
import type { BusinessApp } from '@/components/landing/catalog';
import Developers from '@/components/landing/Developers';
import { AuditFragment, Column, RevokeFragment, SignOnFragment, TenantFragment } from '@/components/landing/Fragments';
import HeroStage from '@/components/landing/HeroStage';
import Pillars from '@/components/landing/Pillars';
import Roadmap from '@/components/landing/Roadmap';
import Showcase from '@/components/landing/Showcase';
import SiteHeader from '@/components/landing/SiteHeader';
import { useReveal } from '@/components/landing/useReveal';
import { StatusBadge } from '@/components/status-badge';
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from '@/components/ui/accordion';
import { Button } from '@/components/ui/button';
import { useAppName } from '@/hooks/use-app-name';

const safeguardsFor = (appName: string) =>
    [
        [Database, 'Data tidak bercampur', 'Setiap tenant mendapat database sendiri.', true],
        [KeyRound, `Password hanya di ${appName}`, 'Aplikasi menerima token berumur pendek.', true],
        [MailCheck, 'Pemilik email dipastikan', 'Email diverifikasi sebelum masuk console.', true],
        [History, 'Perubahan tercatat', 'Jejak audit yang tidak bisa disunting.', true],
        [Ban, 'Tebakan password ditahan', 'Gagal berulang kali dibatasi sementara.', true],
        [UserCog, 'Hak sesuai tugas', 'Hak jurnal dan gaji terpisah dari hak kelola akun.', false],
    ] as const;

const questionsFor = (appName: string) => [
    [
        'Apa yang sudah bisa dipakai sekarang?',
        `Akun ${appName}, sekali masuk, dan console untuk mengatur tenant, perusahaan, anggota, serta aktivasi aplikasi. Sembilan aplikasi bisnis dibangun bertahap sesuai peta jalan.`,
    ],
    [
        'Apakah harus memakai semua aplikasi?',
        'Tidak. Anda memilih yang diperlukan. Tujuh aplikasi di luar HRMS dan FATMS membutuhkan keduanya sebagai dasar.',
    ],
    ['Berapa harganya?', 'Harga belum ditetapkan.'],
    [
        `Bisakah aplikasi buatan kami memakai login ${appName}?`,
        `Bisa, lewat OAuth 2.0 dengan PKCE. Pengelola ${appName} mendaftarkan aplikasinya lebih dulu.`,
    ],
    [
        'Bagaimana kalau kami punya beberapa badan usaha?',
        'Satu tenant bisa memuat beberapa perusahaan dan cabang. Hak akses per perusahaan masih dalam rancangan.',
    ],
];

const footer = [
    [
        'Produk',
        [
            ['#aplikasi', 'Aplikasi'],
            ['#console', 'Console'],
            ['#peta-jalan', 'Peta jalan'],
        ],
    ],
    [
        'Teknis',
        [
            ['#sso', 'Sekali masuk'],
            ['#keamanan', 'Keamanan'],
            ['#pengembang', 'Pengembang'],
        ],
    ],
    [
        'Akun',
        [
            ['/login', 'Masuk'],
            ['/register', 'Daftar'],
            ['/forgot-password', 'Lupa password'],
        ],
    ],
] as const;

const section =
    'scroll-mt-16 border-t bg-linear-to-b from-foreground/[0.035] to-transparent to-40% px-4 py-24 *:mx-auto *:max-w-7xl md:px-6 md:py-32';
const heading = 'text-4xl font-medium tracking-[-0.025em] text-balance md:text-[3.25rem] md:leading-[1.1]';

function Eyebrow({ href, children }: { href: string; children: string }) {
    return (
        <a
            href={href}
            className="mb-5 inline-flex items-center gap-2 text-sm text-muted-foreground hover:text-foreground"
        >
            <span aria-hidden className="size-2 rounded-full bg-foreground" />
            {children}
            <ChevronRight className="size-4" />
        </a>
    );
}

/** A left-set section opening: label, big heading, then a firm first sentence and the rest. */
function Opening({
    label,
    href,
    title,
    lead,
    children,
}: Record<'label' | 'href' | 'title' | 'lead' | 'children', string>) {
    return (
        <div data-reveal>
            <Eyebrow href={href}>{label}</Eyebrow>
            <h2 className={heading}>{title}</h2>
            <p className="mt-6 max-w-xl text-lg leading-relaxed text-muted-foreground">
                <strong className="font-medium text-foreground">{lead}</strong> {children}
            </p>
        </div>
    );
}

/** Heading on the left, its explanation set apart on the right. */
function Split({ title, children }: { title: string; children: string }) {
    return (
        <div data-reveal className="grid items-end gap-6 lg:grid-cols-2">
            <h2 className={`${heading} max-w-xl`}>{title}</h2>
            <p className="max-w-xl leading-relaxed text-muted-foreground lg:justify-self-end">{children}</p>
        </div>
    );
}

export default function Welcome({ apps, signedIn }: { apps: BusinessApp[]; signedIn: boolean }) {
    const appName = useAppName();
    useReveal();

    const start = signedIn ? '/tenants' : '/register';
    const startLabel = signedIn ? 'Buka console' : `Buat akun ${appName}`;

    return (
        <div className="bg-background text-foreground">
            <Head title={`${appName} · Satu akun untuk seluruh perusahaan`} />
            <SiteHeader signedIn={signedIn} />

            <main>
                <div className="px-4 pt-16 md:px-6 md:pt-24">
                    <div className="mx-auto max-w-7xl">
                        <h1 className="rise max-w-4xl text-[clamp(2.5rem,6vw,4.25rem)] leading-[1.08] font-medium tracking-[-0.03em] text-balance">
                            Satu akun untuk seluruh perusahaan
                        </h1>
                        <p className="rise mt-6 max-w-xl text-lg leading-relaxed text-muted-foreground [animation-delay:100ms]">
                            {appName} menyatukan {apps.length} aplikasi bisnis, dari penggajian sampai kasir, di balik
                            satu kali masuk.
                        </p>
                        <div className="rise mt-9 flex flex-wrap items-center gap-x-6 gap-y-4 [animation-delay:180ms]">
                            <Button asChild size="xl">
                                <Link href={start}>{startLabel}</Link>
                            </Button>
                            <a href="#console" className="group text-sm font-medium">
                                <span className="text-muted-foreground">Lihat:</span> console {appName}{' '}
                                <ArrowRight className="inline size-4 transition group-hover:translate-x-1" />
                            </a>
                        </div>
                        <p className="rise mt-6 text-sm text-muted-foreground [animation-delay:240ms]">
                            Akun, sekali masuk, dan console sudah bisa dipakai. Aplikasi bisnis dibangun bertahap.
                        </p>
                    </div>
                </div>

                <HeroStage />

                <section aria-label="Katalog aplikasi" className="px-4 py-16 text-center md:px-6">
                    <p className="text-lg">Sembilan aplikasi, satu akun.</p>
                    <p className="mt-1 text-lg text-muted-foreground">Dari penggajian sampai kasir.</p>
                    <ul className="mx-auto mt-12 grid max-w-4xl grid-cols-3 gap-x-4 gap-y-8 md:grid-cols-5">
                        {apps.map((app) => (
                            <li key={app.code} data-reveal className="flex items-center justify-center gap-2.5">
                                <AppTile code={app.code} className="size-8 border-0 bg-transparent" />
                                <span className="text-lg font-semibold">{app.code}</span>
                            </li>
                        ))}
                    </ul>
                </section>

                <section className={section}>
                    <Split title="Dibuat untuk grup usaha yang rapi">
                        {`Karyawan dicatat sekali, akses diatur dari satu tempat, dan data tiap grup usaha tidak bercampur dengan yang lain. Tiga hal ini menjadi dasar semua aplikasi ${appName}.`}
                    </Split>
                    <Pillars />
                </section>

                <section id="aplikasi" className={section}>
                    <Opening
                        label="Katalog aplikasi"
                        href="#peta-jalan"
                        title="Pilih yang Anda pakai"
                        lead="Mulai dari yang dibutuhkan."
                    >
                        Ketuk aplikasinya, prasyaratnya ikut menyala sendiri.
                    </Opening>
                    <AppPicker apps={apps} signedIn={signedIn} />
                </section>

                <section id="console" className={section}>
                    <Opening
                        label="Console"
                        href="#keamanan"
                        title="Semua diatur dari satu tempat"
                        lead="Ini tampilan aslinya, diisi data contoh."
                    >
                        Ringkasan, aplikasi, anggota, dan jejak audit untuk tiap tenant.
                    </Opening>
                    <Showcase />
                </section>

                <section id="sso" className={section}>
                    <Opening
                        label="Sekali masuk"
                        href="#pengembang"
                        title="Sekali masuk, semua terbuka"
                        lead="Satu identitas untuk semua aplikasi."
                    >
                        Dibuka cepat, dan bisa ditutup sama cepatnya.
                    </Opening>
                    <div className="mt-14 grid border-y lg:grid-cols-2 lg:divide-x">
                        <Column title="Tanpa mengetik ulang" body="Aplikasi berikutnya langsung terbuka.">
                            <SignOnFragment />
                        </Column>
                        <Column title="Akses cepat diputus" body="Penangguhan dan logout berlaku di semua aplikasi.">
                            <RevokeFragment />
                        </Column>
                    </div>
                    <div className="grid border-b lg:grid-cols-2 lg:divide-x">
                        <Column title="Siapa mengubah apa" body="Setiap perubahan tersimpan di jejak audit.">
                            <AuditFragment />
                        </Column>
                        <Column title="Data tidak bercampur" body="Setiap tenant punya database dan hak akses sendiri.">
                            <TenantFragment />
                        </Column>
                    </div>
                </section>

                <section id="keamanan" className={section}>
                    <Split title="Dibangun supaya bisa dipercaya">
                        Kami menandai mana yang sudah berjalan dan mana yang belum.
                    </Split>
                    <ul className="mt-14 grid gap-x-10 gap-y-12 sm:grid-cols-2 lg:grid-cols-3">
                        {safeguardsFor(appName).map(([Icon, title, body, ready]) => (
                            <li key={title} data-reveal>
                                <h3 className="flex flex-wrap items-center gap-2 font-medium">
                                    <Icon className="size-5 text-muted-foreground" /> {title}
                                    {!ready && <StatusBadge tone="neutral">Menyusul</StatusBadge>}
                                </h3>
                                <p className="mt-2 text-sm leading-relaxed text-muted-foreground">{body}</p>
                            </li>
                        ))}
                    </ul>
                </section>

                <section id="pengembang" className={section}>
                    <div className="grid gap-10 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
                        <Opening
                            label="Pengembang"
                            href="#sso"
                            title="Sambungkan aplikasi sendiri"
                            lead="Standar OAuth 2.0."
                        >
                            Bahasa dan framework aplikasi Anda bebas. Empat langkah sampai tahu siapa penggunanya.
                        </Opening>
                        <Developers />
                    </div>
                </section>

                <section id="peta-jalan" className={section}>
                    <Split title="Dibangun bertahap">
                        Urutannya mengikuti ketergantungan antar aplikasi: yang menjadi dasar dikerjakan lebih dulu.
                    </Split>
                    <Roadmap />
                </section>

                <section className={section}>
                    <div className="grid gap-10 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
                        <h2 data-reveal className={`${heading} self-start`}>
                            Pertanyaan umum
                        </h2>
                        <Accordion type="single" collapsible className="border-y">
                            {questionsFor(appName).map(([question, answer]) => (
                                <AccordionItem key={question} value={question}>
                                    <AccordionTrigger className="text-base">{question}</AccordionTrigger>
                                    <AccordionContent className="text-base leading-relaxed text-muted-foreground">
                                        {answer}
                                    </AccordionContent>
                                </AccordionItem>
                            ))}
                        </Accordion>
                    </div>
                </section>

                <section className="border-t px-4 py-24 md:px-6">
                    <div data-reveal className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-8">
                        <div className="flex flex-wrap items-center gap-x-10 gap-y-6">
                            <Illustration className="size-48 md:size-64" />
                            <h2 className="text-3xl font-medium tracking-tight md:text-4xl">Mulai dari satu akun.</h2>
                        </div>
                        <div className="flex flex-wrap gap-3">
                            {!signedIn && (
                                <Button asChild variant="outline" size="xl">
                                    <Link href="/login">Masuk</Link>
                                </Button>
                            )}
                            <Button asChild size="xl">
                                <Link href={start}>{startLabel}</Link>
                            </Button>
                        </div>
                    </div>
                </section>
            </main>

            <footer className="border-t px-4 py-16 md:px-6">
                <div className="mx-auto grid max-w-7xl gap-10 sm:grid-cols-3 lg:grid-cols-[2fr_1fr_1fr_1fr]">
                    <div className="sm:col-span-3 lg:col-span-1">
                        <Logo />
                        <p className="mt-3 text-sm text-muted-foreground">{appName} Enterprise Application Ecosystem</p>
                    </div>
                    {footer.map(([title, links]) => (
                        <nav key={title} aria-label={title}>
                            <p className="text-sm font-medium">{title}</p>
                            <ul className="mt-4 grid gap-3 text-sm">
                                {links.map(([href, label]) => (
                                    <li key={href}>
                                        {href.startsWith('#') ? (
                                            <a href={href} className="text-muted-foreground hover:text-foreground">
                                                {label}
                                            </a>
                                        ) : (
                                            <Link href={href} className="text-muted-foreground hover:text-foreground">
                                                {label}
                                            </Link>
                                        )}
                                    </li>
                                ))}
                            </ul>
                        </nav>
                    ))}
                </div>
            </footer>
        </div>
    );
}

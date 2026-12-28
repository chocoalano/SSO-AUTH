import { Link } from '@inertiajs/react';
import { BellRing, BookOpen, FlaskConical, Gauge, KeyRound, LogIn, ShieldCheck, UsersRound } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

import { Notice } from '@/components/notice';
import { CodeBlock, Snippet, Step } from '@/components/superadmin/code';
import { NuxtPackage } from '@/components/superadmin/nuxt-package';
import * as guide from '@/components/superadmin/package-guide';
import type { Admin } from '@/components/superadmin/types';
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from '@/components/ui/accordion';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import SuperadminLayout from '@/layouts/SuperadminLayout';

interface Props {
    admin: Admin;
    platform: { url: string; authorize: string; token: string; userinfo: string; keys: string; logout: string };
}

const features: { icon: LucideIcon; title: string; text: string }[] = [
    {
        icon: LogIn,
        title: 'Masuk dan keluar',
        text: 'Lewat platform, dengan akun yang terhubung lewat sub yang tak berubah.',
    },
    {
        icon: Gauge,
        title: 'Akses diperiksa ulang',
        text: 'Paling lama tiap 60 detik, dan token diperbarui tanpa saling bertabrakan.',
    },
    {
        icon: UsersRound,
        title: 'Tenant dan peran',
        text: 'Daftar tenant, peran, dan izin orang yang masuk siap dipakai di handler.',
    },
    {
        icon: BellRing,
        title: 'Kabar dari platform',
        text: 'Logout serentak dan perubahan akun diterima, diverifikasi, dan tak bisa diputar ulang.',
    },
    {
        icon: FlaskConical,
        title: 'Platform tiruan',
        text: 'FakePlatform untuk menguji aplikasi Anda tanpa platform sungguhan.',
    },
];

const variables: [string, string, string][] = [
    [
        'SSO_SAS_URL',
        'Wajib',
        'Alamat platform ini, persis sama dengan APP_URL-nya. Harus https (http hanya untuk localhost).',
    ],
    ['SSO_SAS_CLIENT_ID', 'Wajib', 'Client ID dari halaman Klien SSO.'],
    ['SSO_SAS_CLIENT_SECRET', 'Wajib', 'Client secret. Simpan sebagai rahasia, jangan masuk ke repositori.'],
    ['SSO_SAS_CHECK_SECONDS', '60', 'Selang paling lama sebelum akses ditanyakan lagi ke platform. Nilai 1–60.'],
    ['SSO_SAS_HOME', '/', 'Tujuan setelah masuk bila tidak ada halaman yang sedang ditunggu.'],
    [
        'SSO_SAS_LOGOUT_REDIRECT',
        '/',
        'Tujuan setelah keluar. Daftarkan juga sebagai “Alamat setelah keluar” di platform.',
    ],
];

const routes: [string, string, string][] = [
    ['GET', '/auth/sso-sas/redirect', 'Memulai masuk: mengirim orang ke platform.'],
    ['GET', '/auth/sso-sas/callback', 'Tempat platform mengembalikan orang. Daftarkan sebagai alamat kembali.'],
    ['GET', '/auth/sso-sas/home', 'Mengantar orang ke SSO_SAS_HOME.'],
    ['POST', '/auth/sso-sas/logout', 'Keluar di sini dan di platform.'],
    ['POST', '/api/sso-sas/backchannel-logout', 'Menerima kabar orang keluar dari platform.'],
    ['POST', '/api/sso-sas/events', 'Menerima kabar perubahan, penangguhan, dan penghapusan akun.'],
];

const api: [string, string][] = [
    ['sso.sub()', 'Pengenal akun di platform. Tidak pernah berubah.'],
    ['sso.tenants()', 'Tenant yang membuka aplikasi ini bagi orang itu: id, slug, name, role, app_role, permissions.'],
    ['sso.tenant(id)', 'Satu tenant menurut id, atau None.'],
    ['sso.is_member(id)', 'Apakah orang itu anggota tenant tersebut.'],
    ['sso.is_admin(id)', 'Apakah level mereka di aplikasi ini “admin” untuk tenant itu.'],
    ['sso.can(id, "kode.access")', 'Apakah izin itu diberikan; admin juga memegang kode.manage.'],
];

const fakes: [string, string][] = [
    ['person(sub, nama, email)', 'Seseorang yang punya akun di platform.'],
    ['grant(sub, tenants)', 'Tenant yang membuka aplikasi bagi orang itu sekarang.'],
    ['serve()', 'Menjawab token, userinfo, dan kunci. Simpan hasilnya di variabel.'],
    ['authorize(sub)', 'Kode yang diberikan platform setelah orang menyetujui.'],
    ['rename / suspend', 'Mengubah nama orang, atau menangguhkannya di platform.'],
    ['expire_access_tokens()', 'Semua access token habis; refresh token masih berlaku.'],
    ['refuse_refresh_tokens()', 'Platform menolak refresh token.'],
    ['go_down()', 'Platform menjawab dengan galat server.'],
    ['logout_token(sub)', 'Pesan logout back-channel bertanda tangan.'],
    ['event_token(sub, nama, rincian)', 'Pesan event akun, mis. account-updated.'],
    ['userinfo_calls() / refresh_calls()', 'Berapa kali platform ditanya atau token diperbarui.'],
    ['sign / sign_with', 'Menandatangani isi apa pun, untuk pesan yang tak akan dikirim platform.'],
];

const workings: { title: string; text: string }[] = [
    {
        title: 'Bagaimana orang masuk?',
        text: 'Paket mendaftarkan platform sebagai penyedia masuk sosial di Laravel for Rust, dengan PKCE dan state. Setelah platform mengembalikan orang, paket menukar kode dengan token, memanggil sync pada model pengguna Anda, lalu memasukkan mereka lewat guard sesi biasa. Sesi hanya menyimpan penanda sub dan nomor grant. Token disimpan terenkripsi di cache.',
    },
    {
        title: 'Seberapa cepat pencabutan akses terasa?',
        text: 'Paling lama satu menit lewat pemeriksaan berkala. Bila aplikasi menerima pesan dari platform (logout, penangguhan, penghapusan, atau semua akses dicabut), sesi orang itu di aplikasi Anda berakhir pada permintaan berikutnya. Perubahan nama, email, atau tenant memicu pengambilan ulang pada permintaan berikutnya, tanpa menunggu menit habis.',
    },
    {
        title: 'Mengapa token tidak saling bertabrakan?',
        text: 'Refresh token hanya berlaku sekali. Bila beberapa permintaan datang bersamaan saat access token habis, satu permintaan saja yang bertanya ke platform (dengan kunci di cache) dan yang lain memakai hasilnya. Token baru langsung disimpan sebelum dipakai.',
    },
    {
        title: 'Bagaimana pesan dari platform diperiksa?',
        text: 'Tanda tangan RS256 diperiksa dengan kunci publik platform (dari daftar kunci yang disimpan sebentar di cache). Penerbit, audience, dan umur pesan harus cocok, dan setiap pesan hanya diproses sekali menurut jti-nya. Algoritma lain, termasuk none, ditolak dengan 400.',
    },
    {
        title: 'Bila platform tidak bisa dihubungi?',
        text: 'Paket tidak membiarkan orang masuk atas dasar kepercayaan: permintaan yang waktunya memeriksa akses dijawab 503 sampai platform menjawab lagi. Permintaan di dalam selang 60 detik tidak terpengaruh.',
    },
    {
        title: 'Apa yang sengaja tidak ada?',
        text: 'Peniruan pengguna, data bisnis tenant, pemulihan basis data, penyuntingan .env, dan penerbitan ke crates.io. Paket ini publish = false: pasang lewat path atau git.',
    },
];

const problems: { title: string; text: string }[] = [
    {
        title: 'Platform menjawab invalid_redirect_uri atau orang kembali ke halaman galat',
        text: 'Alamat kembali di Klien SSO harus sama persis dengan https://aplikasi-anda/auth/sso-sas/callback, termasuk skema dan port.',
    },
    {
        title: 'Aplikasi gagal start: “SSO_SAS_URL must be an https address”',
        text: 'Isi SSO_SAS_URL dengan alamat https. Hanya localhost dan 127.0.0.1 yang boleh memakai http.',
    },
    {
        title: 'Pesan dari platform selalu ditolak (400)',
        text: 'SSO_SAS_URL harus sama persis dengan APP_URL platform, karena dicocokkan dengan penerbit pesan. SSO_SAS_CLIENT_ID juga harus sama dengan klien yang dipakai, karena dicocokkan dengan audience.',
    },
    {
        title: 'Orang berhasil masuk tetapi daftar tenant kosong',
        text: 'Klien harus dikaitkan ke aplikasi katalog, dan tenant orang itu harus sudah mengaktifkan aplikasinya dan memberinya akses. Tanpa itu platform tidak mengirim tenant.',
    },
    {
        title: 'Logout dari platform tidak mengakhiri sesi di aplikasi',
        text: 'Periksa “Alamat logout back-channel” di Klien SSO dan pakai tombol uji pemberitahuan. Alamat itu harus dapat dijangkau dari internet. Pastikan juga cache bersama dipakai semua instance aplikasi.',
    },
    {
        title: 'Orang keluar sendiri setelah beberapa saat, padahal akunnya baik',
        text: 'Refresh token ditolak. Biasanya karena beberapa instance memakai APP_KEY berbeda, sehingga token di cache tak bisa dibaca, atau cache tidak dibagi antar instance.',
    },
];

export default function Package({ platform }: Props) {
    return (
        <SuperadminLayout
            title="Paket sso-sas"
            subtitle="Panduan developer untuk menghubungkan aplikasi Rust atau Nuxt ke platform ini dengan satu paket."
        >
            <div className="grid gap-6">
                <Tabs defaultValue="rust" className="gap-6">
                    <TabsList aria-label="Jenis aplikasi">
                        <TabsTrigger value="rust">Rust</TabsTrigger>
                        <TabsTrigger value="nuxt">Nuxt (TypeScript)</TabsTrigger>
                    </TabsList>

                    <TabsContent value="nuxt">
                        <NuxtPackage url={platform.url} />
                    </TabsContent>

                    <TabsContent value="rust" className="grid gap-6">
                        <Card>
                            <CardHeader>
                                <div className="flex flex-wrap items-center gap-2">
                                    <Badge variant="secondary">Laravel for Rust</Badge>
                                    <Badge variant="outline">sso_sas 0.1</Badge>
                                </div>
                                <CardTitle className="text-xl">Satu baris untuk masuk lewat platform</CardTitle>
                                <CardDescription>
                                    Daftarkan penyedianya, tulis satu fungsi untuk model pengguna, dan lindungi rute
                                    dengan satu middleware.
                                </CardDescription>
                            </CardHeader>
                            <CardContent className="grid gap-6">
                                <CodeBlock
                                    file="src/app.rs"
                                    code={'providers.add(sso_sas::service_provider::<User>());'}
                                />
                                <ul className="grid gap-4 sm:grid-cols-2 xl:grid-cols-5">
                                    {features.map((feature) => (
                                        <li key={feature.title} className="grid content-start gap-1.5">
                                            <span className="flex size-8 items-center justify-center rounded-lg bg-muted">
                                                <feature.icon className="size-4" />
                                            </span>
                                            <span className="text-sm font-medium">{feature.title}</span>
                                            <span className="text-xs text-muted-foreground">{feature.text}</span>
                                        </li>
                                    ))}
                                </ul>
                            </CardContent>
                        </Card>

                        <Tabs defaultValue="start">
                            <TabsList className="w-full flex-wrap justify-start group-data-horizontal/tabs:h-auto *:h-auto sm:w-fit">
                                <TabsTrigger value="start">Mulai cepat</TabsTrigger>
                                <TabsTrigger value="reference">Rujukan</TabsTrigger>
                                <TabsTrigger value="testing">Menguji</TabsTrigger>
                                <TabsTrigger value="how">Cara kerja</TabsTrigger>
                                <TabsTrigger value="problems">Masalah umum</TabsTrigger>
                            </TabsList>

                            <TabsContent value="start" className="mt-4">
                                <Card>
                                    <CardHeader>
                                        <CardTitle>Enam langkah</CardTitle>
                                        <CardDescription>
                                            Dari aplikasi Laravel for Rust yang sudah punya model User dan guard sesi.
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        <ol className="grid">
                                            <Step number={1} title="Daftarkan aplikasi sebagai klien SSO">
                                                <p className="text-sm text-muted-foreground">
                                                    Buka{' '}
                                                    <Button variant="link" className="h-auto p-0" asChild>
                                                        <Link href="/superadmin/clients">Klien SSO</Link>
                                                    </Button>
                                                    , pilih Daftarkan klien, dan isi alamat berikut (ganti{' '}
                                                    <code className="font-mono text-xs">aplikasi-anda.id</code> dengan
                                                    alamat aplikasi).
                                                </p>
                                                <div className="overflow-x-auto rounded-lg border">
                                                    <Table>
                                                        <TableHeader>
                                                            <TableRow>
                                                                <TableHead>Isian</TableHead>
                                                                <TableHead>Nilai</TableHead>
                                                            </TableRow>
                                                        </TableHeader>
                                                        <TableBody>
                                                            {(
                                                                [
                                                                    [
                                                                        'Alamat kembali',
                                                                        'https://aplikasi-anda.id/auth/sso-sas/callback',
                                                                    ],
                                                                    [
                                                                        'Alamat setelah keluar',
                                                                        'https://aplikasi-anda.id/',
                                                                    ],
                                                                    [
                                                                        'Alamat logout back-channel',
                                                                        'https://aplikasi-anda.id/api/sso-sas/backchannel-logout',
                                                                    ],
                                                                    [
                                                                        'Alamat pemberitahuan akun',
                                                                        'https://aplikasi-anda.id/api/sso-sas/events',
                                                                    ],
                                                                ] as const
                                                            ).map(([label, value]) => (
                                                                <TableRow key={label}>
                                                                    <TableCell className="whitespace-nowrap">
                                                                        {label}
                                                                    </TableCell>
                                                                    <TableCell>
                                                                        <Snippet
                                                                            value={value}
                                                                            label={`Salin ${label.toLowerCase()}`}
                                                                        />
                                                                    </TableCell>
                                                                </TableRow>
                                                            ))}
                                                        </TableBody>
                                                    </Table>
                                                </div>
                                                <p className="text-sm text-muted-foreground">
                                                    Kaitkan ke aplikasi katalog agar tenant dan perannya ikut terkirim.
                                                    Salin Client ID dan Client secret: secret hanya tampil sekali.
                                                </p>
                                            </Step>

                                            <Step number={2} title="Tambahkan paket">
                                                <p className="text-sm text-muted-foreground">
                                                    Paket ada di folder{' '}
                                                    <code className="font-mono text-xs">packages/sso-sas</code> pada
                                                    repositori platform dan belum diterbitkan ke crates.io. Pasang lewat
                                                    path atau git.
                                                </p>
                                                <CodeBlock file="Cargo.toml" code={guide.dependency} />
                                            </Step>

                                            <Step number={3} title="Isi pengaturan">
                                                <CodeBlock file=".env" code={guide.environment(platform.url)} />
                                            </Step>

                                            <Step number={4} title="Daftarkan penyedia dan siapkan tabel pengguna">
                                                <CodeBlock file="src/app.rs" code={guide.provider} />
                                                <CodeBlock
                                                    file="database/migrations/…_add_sub_to_users_table.rs"
                                                    code={guide.migration}
                                                />
                                                <p className="text-sm text-muted-foreground">
                                                    Orang yang masuk lewat platform tidak punya kata sandi di aplikasi
                                                    Anda, jadi kolom <code className="font-mono text-xs">password</code>{' '}
                                                    boleh kosong.
                                                </p>
                                            </Step>

                                            <Step number={5} title="Tulis satu fungsi untuk model pengguna">
                                                <CodeBlock file="src/models/user.rs" code={guide.account} />
                                            </Step>

                                            <Step number={6} title="Arahkan halaman masuk dan lindungi rute" last>
                                                <CodeBlock file="src/http/handlers/sessions.rs" code={guide.login} />
                                                <CodeBlock file="src/routes/web.rs" code={guide.routes} />
                                                <CodeBlock file="src/http/handlers/reports.rs" code={guide.handler} />
                                                <CodeBlock file="resources/js/…" code={guide.signOut} />
                                                <Notice tone="info" title="Urutan middleware">
                                                    Verify berada setelah Authenticate. Tanpa Authenticate, tamu yang
                                                    belum masuk tidak dialihkan ke platform dan Sso akan menolak dengan
                                                    galat 500. Bila crate aplikasi Anda bukan{' '}
                                                    <code className="font-mono text-xs">app</code>, tambahkan{' '}
                                                    <code className="font-mono text-xs">
                                                        auth.discover(env!("CARGO_CRATE_NAME"))
                                                    </code>{' '}
                                                    di with_auth agar halaman login bertanda ditemukan; tanpa itu tamu
                                                    mendapat 401.
                                                </Notice>
                                            </Step>
                                        </ol>
                                    </CardContent>
                                </Card>
                            </TabsContent>

                            <TabsContent value="reference" className="mt-4 grid gap-6">
                                <div className="grid gap-6 lg:grid-cols-2">
                                    <Card className="min-w-0">
                                        <CardHeader>
                                            <CardTitle>Alamat platform ini</CardTitle>
                                            <CardDescription>
                                                Dipakai paket secara otomatis dari SSO_SAS_URL.
                                            </CardDescription>
                                        </CardHeader>
                                        <CardContent className="grid gap-3">
                                            {(
                                                [
                                                    ['Penerbit (SSO_SAS_URL)', platform.url],
                                                    ['Otorisasi', platform.authorize],
                                                    ['Token', platform.token],
                                                    ['Userinfo', platform.userinfo],
                                                    ['Kunci publik', platform.keys],
                                                    ['Keluar', platform.logout],
                                                ] as const
                                            ).map(([label, value]) => (
                                                <div key={label} className="grid min-w-0 gap-1">
                                                    <span className="text-xs text-muted-foreground">{label}</span>
                                                    <Snippet value={value} label={`Salin ${label.toLowerCase()}`} />
                                                </div>
                                            ))}
                                        </CardContent>
                                    </Card>

                                    <Card className="min-w-0">
                                        <CardHeader>
                                            <CardTitle>Pengaturan</CardTitle>
                                            <CardDescription>Dibaca dari lingkungan aplikasi Anda.</CardDescription>
                                        </CardHeader>
                                        <CardContent>
                                            <div className="overflow-x-auto rounded-lg border">
                                                <Table>
                                                    <TableHeader>
                                                        <TableRow>
                                                            <TableHead>Nama</TableHead>
                                                            <TableHead>Bawaan</TableHead>
                                                            <TableHead>Keterangan</TableHead>
                                                        </TableRow>
                                                    </TableHeader>
                                                    <TableBody>
                                                        {variables.map(([name, fallback, text]) => (
                                                            <TableRow key={name}>
                                                                <TableCell className="align-top font-mono text-xs whitespace-nowrap">
                                                                    {name}
                                                                </TableCell>
                                                                <TableCell className="align-top text-xs whitespace-nowrap">
                                                                    {fallback}
                                                                </TableCell>
                                                                <TableCell className="min-w-56 text-xs whitespace-normal text-muted-foreground">
                                                                    {text}
                                                                </TableCell>
                                                            </TableRow>
                                                        ))}
                                                    </TableBody>
                                                </Table>
                                            </div>
                                        </CardContent>
                                    </Card>
                                </div>

                                <div className="grid gap-6 lg:grid-cols-2">
                                    <Card className="min-w-0">
                                        <CardHeader>
                                            <CardTitle>Rute yang ditambahkan paket</CardTitle>
                                            <CardDescription>Tidak perlu ditulis ulang.</CardDescription>
                                        </CardHeader>
                                        <CardContent>
                                            <div className="overflow-x-auto rounded-lg border">
                                                <Table>
                                                    <TableBody>
                                                        {routes.map(([method, path, text]) => (
                                                            <TableRow key={path}>
                                                                <TableCell className="align-top">
                                                                    <Badge
                                                                        variant={
                                                                            method === 'GET' ? 'secondary' : 'outline'
                                                                        }
                                                                    >
                                                                        {method}
                                                                    </Badge>
                                                                </TableCell>
                                                                <TableCell className="align-top font-mono text-xs whitespace-nowrap">
                                                                    {path}
                                                                </TableCell>
                                                                <TableCell className="min-w-48 text-xs whitespace-normal text-muted-foreground">
                                                                    {text}
                                                                </TableCell>
                                                            </TableRow>
                                                        ))}
                                                    </TableBody>
                                                </Table>
                                            </div>
                                        </CardContent>
                                    </Card>

                                    <Card className="min-w-0">
                                        <CardHeader>
                                            <CardTitle>Sso di handler</CardTitle>
                                            <CardDescription>Tersedia di rute yang memakai Verify.</CardDescription>
                                        </CardHeader>
                                        <CardContent>
                                            <div className="overflow-x-auto rounded-lg border">
                                                <Table>
                                                    <TableBody>
                                                        {api.map(([name, text]) => (
                                                            <TableRow key={name}>
                                                                <TableCell className="align-top font-mono text-xs whitespace-nowrap">
                                                                    {name}
                                                                </TableCell>
                                                                <TableCell className="min-w-48 text-xs whitespace-normal text-muted-foreground">
                                                                    {text}
                                                                </TableCell>
                                                            </TableRow>
                                                        ))}
                                                    </TableBody>
                                                </Table>
                                            </div>
                                        </CardContent>
                                    </Card>
                                </div>

                                <Notice tone="warning" title="Cache bersama dan APP_KEY yang sama">
                                    Token, penanda pencabutan, dan jti disimpan di cache. Bila aplikasi berjalan di
                                    lebih dari satu instance, pakai cache yang dibagi (Redis atau database) dan APP_KEY
                                    yang sama di semua instance. Cache memori hanya cocok untuk satu proses.
                                </Notice>
                            </TabsContent>

                            <TabsContent value="testing" className="mt-4 grid gap-6">
                                <Card className="min-w-0">
                                    <CardHeader>
                                        <CardTitle>Uji tanpa platform sungguhan</CardTitle>
                                        <CardDescription>
                                            Aktifkan fitur <code className="font-mono text-xs">testing</code> pada
                                            dev-dependencies, lalu pakai FakePlatform.
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent className="grid gap-4">
                                        <CodeBlock file="tests/sso.rs" code={guide.testing} />
                                        <p className="text-sm text-muted-foreground">
                                            Panggil <code className="font-mono text-xs">serve()</code> di dalam tes yang
                                            memakai{' '}
                                            <code className="font-mono text-xs">#[laravel::test(app = create)]</code>,
                                            karena fake HTTP hanya berlaku di dalam aplikasi. Pakai{' '}
                                            <code className="font-mono text-xs">app.travel(61.seconds())</code> untuk
                                            melewati selang 60 detik.
                                        </p>
                                    </CardContent>
                                </Card>

                                <Card className="min-w-0">
                                    <CardHeader>
                                        <CardTitle>Yang bisa diatur FakePlatform</CardTitle>
                                    </CardHeader>
                                    <CardContent>
                                        <div className="overflow-x-auto rounded-lg border">
                                            <Table>
                                                <TableBody>
                                                    {fakes.map(([name, text]) => (
                                                        <TableRow key={name}>
                                                            <TableCell className="align-top font-mono text-xs whitespace-nowrap">
                                                                {name}
                                                            </TableCell>
                                                            <TableCell className="min-w-44 text-xs whitespace-normal text-muted-foreground">
                                                                {text}
                                                            </TableCell>
                                                        </TableRow>
                                                    ))}
                                                </TableBody>
                                            </Table>
                                        </div>
                                    </CardContent>
                                </Card>
                            </TabsContent>

                            <TabsContent value="how" className="mt-4">
                                <Card>
                                    <CardHeader>
                                        <div className="flex items-center gap-2">
                                            <ShieldCheck className="size-4 text-muted-foreground" />
                                            <CardTitle>Yang perlu dipahami developer</CardTitle>
                                        </div>
                                        <CardDescription>
                                            Ringkas, supaya tidak ada kejutan di produksi.
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        <Accordion type="single" collapsible defaultValue="0">
                                            {workings.map((item, index) => (
                                                <AccordionItem key={item.title} value={String(index)}>
                                                    <AccordionTrigger>{item.title}</AccordionTrigger>
                                                    <AccordionContent className="text-muted-foreground">
                                                        {item.text}
                                                    </AccordionContent>
                                                </AccordionItem>
                                            ))}
                                        </Accordion>
                                    </CardContent>
                                </Card>
                            </TabsContent>

                            <TabsContent value="problems" className="mt-4">
                                <Card>
                                    <CardHeader>
                                        <div className="flex items-center gap-2">
                                            <KeyRound className="size-4 text-muted-foreground" />
                                            <CardTitle>Masalah umum dan jalan keluarnya</CardTitle>
                                        </div>
                                        <CardDescription>
                                            Untuk memeriksa pengiriman kabar ke aplikasi, pakai tombol uji pemberitahuan
                                            di halaman klien.
                                        </CardDescription>
                                    </CardHeader>
                                    <CardContent>
                                        <Accordion type="single" collapsible>
                                            {problems.map((item, index) => (
                                                <AccordionItem key={item.title} value={String(index)}>
                                                    <AccordionTrigger>{item.title}</AccordionTrigger>
                                                    <AccordionContent className="text-muted-foreground">
                                                        {item.text}
                                                    </AccordionContent>
                                                </AccordionItem>
                                            ))}
                                        </Accordion>
                                    </CardContent>
                                </Card>
                            </TabsContent>
                        </Tabs>
                    </TabsContent>
                </Tabs>

                <p className="flex items-center gap-2 text-xs text-muted-foreground">
                    <BookOpen className="size-3.5 shrink-0" />
                    Panduan ini hanya ada di panel superadmin. Developer menerimanya dari Anda.
                </p>
            </div>
        </SuperadminLayout>
    );
}

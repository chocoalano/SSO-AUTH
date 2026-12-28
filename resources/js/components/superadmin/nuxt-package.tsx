import { Link } from '@inertiajs/react';

import { Notice } from '@/components/notice';
import { CodeBlock, Snippet, Step } from '@/components/superadmin/code';
import * as guide from '@/components/superadmin/nuxt-guide';
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from '@/components/ui/accordion';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';

const registration = [
    ['Alamat kembali', 'https://aplikasi-anda.id/auth/sso-sas/callback'],
    ['Alamat setelah keluar', 'https://aplikasi-anda.id/'],
    ['Alamat logout back-channel', 'https://aplikasi-anda.id/api/sso-sas/backchannel-logout'],
    ['Alamat pemberitahuan akun', 'https://aplikasi-anda.id/api/sso-sas/events'],
] as const;

const variables: [string, string, string][] = [
    [
        'SSO_SAS_URL',
        'Wajib',
        'Alamat platform ini, persis sama dengan APP_URL-nya. Harus https (http hanya untuk localhost).',
    ],
    ['SSO_SAS_CLIENT_ID', 'Wajib', 'Client ID dari halaman Klien SSO.'],
    ['SSO_SAS_CLIENT_SECRET', 'Wajib', 'Client secret. Simpan sebagai rahasia, jangan masuk ke repositori.'],
    [
        'SSO_SAS_APP_URL',
        'Wajib',
        'Alamat publik aplikasi Anda, termasuk subjalur bila ada. Untuk subjalur, atur juga app.baseURL di nuxt.config.ts dengan jalur yang sama.',
    ],
    ['SSO_SAS_SECRET', 'Wajib', 'Minimal 32 karakter, untuk mengenkripsi token. Sama di semua instance.'],
    ['SSO_SAS_REDIS_URL', 'kosong', 'Kosong berarti sesi disimpan di memori, hanya untuk satu instance.'],
    ['SSO_SAS_CHECK_SECONDS', '60', 'Selang paling lama sebelum akses ditanyakan lagi ke platform. Nilai 1–60.'],
    ['SSO_SAS_SESSION_MINUTES', '120', 'Sesi berakhir bila diam selama ini. Minimal 2.'],
    ['SSO_SAS_HOME', '/', 'Tujuan setelah masuk bila tidak ada halaman yang sedang ditunggu.'],
    ['SSO_SAS_LOGOUT_REDIRECT', '/', 'Tujuan setelah keluar. Daftarkan di platform, dan jangan lindungi halamannya.'],
];

const routes: [string, string, string][] = [
    ['GET', '/auth/sso-sas/redirect', 'Memulai masuk: mengirim orang ke platform. Menerima ?returnTo=.'],
    ['GET', '/auth/sso-sas/callback', 'Tempat platform mengembalikan orang. Daftarkan sebagai alamat kembali.'],
    ['GET', '/auth/sso-sas/home', 'Mengantar orang ke SSO_SAS_HOME.'],
    ['GET', '/auth/sso-sas/session', 'Siapa yang masuk, untuk halaman. Tanpa token.'],
    ['POST', '/auth/sso-sas/logout', 'Keluar di sini dan di platform.'],
    ['POST', '/api/sso-sas/backchannel-logout', 'Menerima kabar orang keluar dari platform.'],
    ['POST', '/api/sso-sas/events', 'Menerima kabar perubahan, penangguhan, dan penghapusan akun.'],
];

const api: [string, string][] = [
    ['requireSso(event)', 'Di server. Menolak dengan 401 atau 403, atau mengembalikan orang yang masuk.'],
    ['getSso(event)', 'Sama, tetapi null alih-alih menolak. Masih melempar 503 bila platform tidak bisa ditanya.'],
    ['getSsoAccessToken(event)', 'Token untuk memanggil platform dari server. Jangan dikirim ke browser.'],
    ['sso.sub / sso.userId', 'Pengenal tetap di platform, dan pengenal yang dikembalikan sync.'],
    ['sso.tenants / sso.tenant(id)', 'Tenant yang membuka aplikasi ini: id, slug, name, role, appRole, permissions.'],
    ['sso.isMember(id) / sso.isAdmin(id)', 'Anggota tenant itu, dan apakah levelnya “admin”.'],
    ['sso.can(id, "kode.access")', 'Apakah izin itu diberikan; admin juga memegang kode.manage.'],
    [
        'useSso()',
        'Di halaman: loggedIn, user, tenants, loaded, error, login(), logout(), refresh(). login(returnTo) ditulis tanpa app.baseURL.',
    ],
];

const fakes: [string, string][] = [
    ['person, grant, rename, suspend', 'Mengatur orang dan tenantnya di platform tiruan.'],
    ['approve(sub) / authorize(sub)', 'Menyetujui lewat browser, atau mengambil kode untuk callback.'],
    ['expireAccessTokens(), refuseRefreshTokens(), goDown()', 'Keadaan gagal.'],
    ['logoutToken(sub), eventToken(sub, nama, rincian)', 'Pesan bertanda tangan seperti yang dikirim platform.'],
    ['userinfoCalls, refreshCalls, authorizeCalls', 'Berapa kali platform ditanya.'],
    ['sign / signWith', 'Menandatangani isi apa pun, untuk pesan yang tak akan dikirim platform.'],
];

const workings: { title: string; text: string }[] = [
    {
        title: 'Bagaimana orang masuk?',
        text: 'Modul mengarahkan orang ke platform dengan PKCE dan state, menukar kode di server, lalu memanggil sync. Cookie hanya berisi nomor sesi acak. Token disimpan terenkripsi di server dan tidak pernah sampai ke browser.',
    },
    {
        title: 'Seberapa cepat pencabutan akses terasa?',
        text: 'Paling lama satu menit lewat pemeriksaan berkala. Pesan dari platform (logout, penangguhan, penghapusan, atau semua akses dicabut) mengakhiri sesi pada permintaan berikutnya.',
    },
    {
        title: 'Apa yang melindungi data?',
        text: 'requireSso di handler server. Middleware halaman hanya kenyamanan: ia mengarahkan tamu untuk masuk, tetapi tidak menjaga API Anda. Untuk POST, PUT, PATCH, dan DELETE, requireSso juga menolak permintaan dari asal lain (403), kecuali diberi crossOrigin: true.',
    },
    {
        title: 'Lebih dari satu instance?',
        text: 'Pasang ioredis dan isi SSO_SAS_REDIS_URL, dengan SSO_SAS_SECRET yang sama di semua instance. Tanpa Redis, sesi ada di memori dan hilang saat restart.',
    },
    {
        title: 'Bila platform tidak bisa dihubungi?',
        text: 'Permintaan yang waktunya memeriksa akses dijawab 503 dan sesinya tidak dihapus. Tidak ada yang diloloskan atas dasar kepercayaan.',
    },
    {
        title: 'Apa keterbatasannya?',
        text: 'Perlu server Nuxt yang berjalan (bukan nuxt generate atau runtime edge). Platform mengulang pemberitahuan gagal sampai sekitar 36 menit, jadi penangguhan yang terlambat bisa tiba sesudah pemulihan.',
    },
];

const problems: { title: string; text: string }[] = [
    {
        title: 'Platform menjawab invalid_redirect_uri',
        text: 'Alamat kembali di Klien SSO harus sama persis dengan SSO_SAS_APP_URL ditambah /auth/sso-sas/callback.',
    },
    {
        title: 'Orang kembali dengan sso_error=invalid_state',
        text: 'Halaman callback dimuat ulang, atau masuk dibiarkan lebih dari 10 menit. Pastikan juga SSO_SAS_APP_URL memakai nama host yang sama dengan yang dibuka orang.',
    },
    {
        title: 'sso_error=invalid_issuer, atau pesan dari platform selalu 400',
        text: 'SSO_SAS_URL harus sama persis dengan APP_URL platform. SSO_SAS_CLIENT_ID harus sama dengan klien yang dipakai.',
    },
    {
        title: 'POST dijawab 403',
        text: 'Permintaan bukan dari aplikasi ini, atau SSO_SAS_APP_URL tidak sama dengan alamat yang dibuka di browser.',
    },
    {
        title: 'Orang berhasil masuk tetapi daftar tenant kosong',
        text: 'Klien harus dikaitkan ke aplikasi katalog, dan tenant orang itu harus sudah mengaktifkan aplikasinya dan memberinya akses.',
    },
    {
        title: 'Orang keluar sendiri padahal akunnya baik',
        text: 'Beberapa instance tanpa Redis bersama, atau SSO_SAS_SECRET berbeda antar instance.',
    },
    {
        title: 'Permintaan dijawab 503',
        text: 'Platform atau Redis tidak bisa dihubungi. Bila log menyebut SSO_SAS_CLIENT_ID, client ID atau secret salah. Sesi tidak dihapus.',
    },
];

function Code({ children }: { children: string }) {
    return <code className="font-mono text-xs">{children}</code>;
}

/** The guide for Nuxt applications. */
export function NuxtPackage({ url }: { url: string }) {
    return (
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
                        <div className="flex flex-wrap items-center gap-2">
                            <Badge variant="secondary">Nuxt 4.7+</Badge>
                            <Badge variant="outline">sso-sas-nuxt 0.1</Badge>
                        </div>
                        <CardTitle>Enam langkah</CardTitle>
                        <CardDescription>Dari aplikasi Nuxt dengan server yang berjalan.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <ol className="grid">
                            <Step number={1} title="Daftarkan aplikasi sebagai klien SSO">
                                <p className="text-sm text-muted-foreground">
                                    Buka{' '}
                                    <Button variant="link" className="h-auto p-0" asChild>
                                        <Link href="/superadmin/clients">Klien SSO</Link>
                                    </Button>
                                    , pilih Daftarkan klien, dan isi alamat berikut (ganti <Code>aplikasi-anda.id</Code>
                                    ).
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
                                            {registration.map(([label, value]) => (
                                                <TableRow key={label}>
                                                    <TableCell className="whitespace-nowrap">{label}</TableCell>
                                                    <TableCell>
                                                        <Snippet value={value} label={`Salin ${label.toLowerCase()}`} />
                                                    </TableCell>
                                                </TableRow>
                                            ))}
                                        </TableBody>
                                    </Table>
                                </div>
                                <p className="text-sm text-muted-foreground">
                                    Kaitkan ke aplikasi katalog agar tenant dan perannya ikut terkirim. Secret hanya
                                    tampil sekali.
                                </p>
                            </Step>

                            <Step number={2} title="Pasang paket">
                                <p className="text-sm text-muted-foreground">
                                    Pasang dari npm, lalu daftarkan modulnya di <Code>nuxt.config.ts</Code>.
                                </p>
                                <CodeBlock file="terminal" code={guide.install} />
                                <CodeBlock file="nuxt.config.ts" code={guide.module} />
                            </Step>

                            <Step number={3} title="Isi pengaturan">
                                <CodeBlock file=".env" code={guide.environment(url)} />
                                <p className="text-muted-foreground">
                                    Server hasil build tidak membaca .env. Di produksi, isi variabel lingkungan lewat
                                    server atau Docker.
                                </p>
                            </Step>

                            <Step number={4} title="Hubungkan data pengguna">
                                <CodeBlock file="server/plugins/sso.ts" code={guide.account} />
                            </Step>

                            <Step number={5} title="Lindungi handler server">
                                <CodeBlock file="server/api/tenants/[tenant]/reports.get.ts" code={guide.handler} />
                                <Notice tone="info" title="Ini yang melindungi data">
                                    Panggil requireSso di setiap handler yang menyajikan atau mengubah data orang.
                                </Notice>
                            </Step>

                            <Step number={6} title="Pakai di halaman" last>
                                <CodeBlock file="app/pages/dashboard.vue" code={guide.page} />
                            </Step>
                        </ol>
                    </CardContent>
                </Card>
            </TabsContent>

            <TabsContent value="reference" className="mt-4 grid gap-6">
                <Card className="min-w-0">
                    <CardHeader>
                        <CardTitle>Pengaturan</CardTitle>
                        <CardDescription>
                            Dibaca saat server berjalan. runtimeConfig.ssoSas boleh menimpanya.
                        </CardDescription>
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

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card className="min-w-0">
                        <CardHeader>
                            <CardTitle>Rute yang ditambahkan modul</CardTitle>
                            <CardDescription>Tidak perlu ditulis ulang.</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <div className="overflow-x-auto rounded-lg border">
                                <Table>
                                    <TableBody>
                                        {routes.map(([method, path, text]) => (
                                            <TableRow key={path}>
                                                <TableCell className="align-top">
                                                    <Badge variant={method === 'GET' ? 'secondary' : 'outline'}>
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
                            <CardTitle>Fungsi yang tersedia</CardTitle>
                            <CardDescription>Diimpor otomatis oleh Nuxt.</CardDescription>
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
            </TabsContent>

            <TabsContent value="testing" className="mt-4 grid gap-6">
                <Card className="min-w-0">
                    <CardHeader>
                        <CardTitle>Uji tanpa platform sungguhan</CardTitle>
                        <CardDescription>
                            FakePlatform adalah server sungguhan di 127.0.0.1, jadi cocok dengan tes ujung ke ujung
                            Nuxt.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <CodeBlock file="test/sso.test.ts" code={guide.testing} />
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
                                            <TableCell className="align-top font-mono text-xs">{name}</TableCell>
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
                        <CardTitle>Yang perlu dipahami developer</CardTitle>
                        <CardDescription>Ringkas, supaya tidak ada kejutan di produksi.</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <Accordion type="single" collapsible defaultValue="0">
                            {workings.map((item, index) => (
                                <AccordionItem key={item.title} value={String(index)}>
                                    <AccordionTrigger>{item.title}</AccordionTrigger>
                                    <AccordionContent className="text-muted-foreground">{item.text}</AccordionContent>
                                </AccordionItem>
                            ))}
                        </Accordion>
                    </CardContent>
                </Card>
            </TabsContent>

            <TabsContent value="problems" className="mt-4">
                <Card>
                    <CardHeader>
                        <CardTitle>Masalah umum dan jalan keluarnya</CardTitle>
                        <CardDescription>
                            Untuk memeriksa pengiriman kabar ke aplikasi, pakai tombol uji pemberitahuan di halaman
                            klien.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <Accordion type="single" collapsible>
                            {problems.map((item, index) => (
                                <AccordionItem key={item.title} value={String(index)}>
                                    <AccordionTrigger>{item.title}</AccordionTrigger>
                                    <AccordionContent className="text-muted-foreground">{item.text}</AccordionContent>
                                </AccordionItem>
                            ))}
                        </Accordion>
                    </CardContent>
                </Card>
            </TabsContent>
        </Tabs>
    );
}
